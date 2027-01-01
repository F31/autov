use autov_app::agent_runtime::{
    run_agent_loop_with_transport, AgentChatMessage, AgentFunctionCall, AgentRuntimeConfig,
    AgentToolCall, ChatChoice, ChatCompletionResponse, ChatCompletionTransport, ChatUsage,
};
use autov_app::service::HostService;
use autov_contracts::agent_run::{
    AgentRunLimits, AgentRunMode, AgentRunRecord, AgentRunStatus, AgentRunStopReason,
};
use autov_contracts::api::{HostRequest, HostResponse};
use autov_contracts::capability::{
    MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult, RenderSpec,
    RenderedFrames,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{ProjectId, RevisionId, WorkspaceId};
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
};
use autov_contracts::project::{CreateProjectRequest, VideoGoalSpec};
use serde_json::Value;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(path.join(".autov"))?;
        Ok(Self { path })
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct UnusedRenderer;
impl Scene2DRenderer for UnusedRenderer {
    fn render_frames(
        &self,
        _spec: &RenderSpec,
        _output_dir: &Path,
        _cancel: &CancelToken,
    ) -> CoreResult<RenderedFrames> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "agent runtime test does not render",
        ))
    }
}

struct UnusedProbe;
impl MediaProbeProvider for UnusedProbe {
    fn probe(
        &self,
        _request: &MediaProbeRequest,
        _cancel: &CancelToken,
    ) -> CoreResult<MediaProbeResult> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "agent runtime test does not probe",
        ))
    }
}

struct UnusedComposer;
impl MediaComposeProvider for UnusedComposer {
    fn compose_frames(
        &self,
        _request: &MediaComposeRequest,
        _cancel: &CancelToken,
    ) -> CoreResult<MediaComposeResult> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "agent runtime test does not compose",
        ))
    }
}

fn providers() -> Arc<Providers> {
    Arc::new(Providers {
        renderer: Arc::new(UnusedRenderer),
        media_probe: Arc::new(UnusedProbe),
        media_compose: Arc::new(UnusedComposer),
        media_ops: None,
        source_fetch: None,
        local_import: None,
    })
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn service(workspace: &TestDir) -> HostService {
    HostService::new(
        workspace.path.clone(),
        WorkspaceId::default_workspace().expect("workspace"),
        1,
        providers(),
    )
}

fn create_project(
    service: &HostService,
    project_id: &str,
) -> Result<(ProjectId, RevisionId), Box<dyn std::error::Error>> {
    let project_id = ProjectId::new(project_id)?;
    match service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        project_id: Some(project_id.clone()),
        name: "Agent Runtime Project".to_owned(),
        goal: VideoGoalSpec::new("Build a short training video"),
        initial_composition: None,
        actor: "agent-test".to_owned(),
    }))) {
        HostResponse::ProjectCreated(created) => Ok((
            created.project.project_id,
            created.initial_revision.revision_id,
        )),
        HostResponse::Error(error) => Err(Box::new(error)),
        other => Err(format!("unexpected project response: {other:?}").into()),
    }
}

fn create_run(
    service: &HostService,
    run_id: &str,
    project_id: &ProjectId,
    revision_id: &RevisionId,
    mode: AgentRunMode,
    limits: AgentRunLimits,
) -> Result<AgentRunRecord, Box<dyn std::error::Error>> {
    let run = AgentRunRecord::new(
        run_id.to_owned(),
        project_id.clone(),
        revision_id.clone(),
        mode,
        limits,
        Vec::new(),
        now_ms(),
    )?;
    match service.handle(HostRequest::CreateAgentRun(Box::new(run.clone()))) {
        HostResponse::AgentRun(Some(saved)) => Ok(saved),
        HostResponse::Error(error) => Err(Box::new(error)),
        other => Err(format!("unexpected agent run response: {other:?}").into()),
    }
}

fn limits(max_steps: u32, max_cost_units: u64) -> AgentRunLimits {
    AgentRunLimits {
        max_steps,
        max_elapsed_ms: 120_000,
        max_cost_units,
        max_consecutive_failures: 3,
    }
}

struct ScriptedTransport {
    responses: VecDeque<ChatCompletionResponse>,
}

struct FailingTransport {
    calls: u32,
}

impl ChatCompletionTransport for FailingTransport {
    fn complete(&mut self, _request: &Value) -> CoreResult<ChatCompletionResponse> {
        self.calls = self.calls.saturating_add(1);
        Err(CoreError::new(
            ErrorCode::Io,
            "scripted loopback transport failure",
        ))
    }
}

struct DelayedTransport {
    delay: Duration,
    response: Option<ChatCompletionResponse>,
}

impl ChatCompletionTransport for DelayedTransport {
    fn complete(&mut self, _request: &Value) -> CoreResult<ChatCompletionResponse> {
        std::thread::sleep(self.delay);
        self.response
            .take()
            .ok_or_else(|| CoreError::new(ErrorCode::Internal, "delayed transport has no response"))
    }
}

impl ScriptedTransport {
    fn new(responses: Vec<ChatCompletionResponse>) -> Self {
        Self {
            responses: responses.into(),
        }
    }
}

impl ChatCompletionTransport for ScriptedTransport {
    fn complete(&mut self, _request: &Value) -> CoreResult<ChatCompletionResponse> {
        self.responses.pop_front().ok_or_else(|| {
            CoreError::new(ErrorCode::Internal, "scripted transport has no response")
        })
    }
}

fn tool_response(name: &str, arguments: &str, total_tokens: u64) -> ChatCompletionResponse {
    ChatCompletionResponse {
        choices: vec![ChatChoice {
            message: AgentChatMessage {
                role: "assistant".to_owned(),
                content: Some(String::new()),
                tool_calls: Some(vec![AgentToolCall {
                    id: Some("call-1".to_owned()),
                    tool_type: Some("function".to_owned()),
                    function: AgentFunctionCall {
                        name: name.to_owned(),
                        arguments: Value::String(arguments.to_owned()),
                    },
                }]),
                tool_call_id: None,
            },
        }],
        usage: Some(ChatUsage {
            prompt_tokens: total_tokens.saturating_sub(2),
            completion_tokens: 2,
            total_tokens,
        }),
        model: Some("scripted-model".to_owned()),
    }
}

fn final_response(text: &str, total_tokens: u64) -> ChatCompletionResponse {
    ChatCompletionResponse {
        choices: vec![ChatChoice {
            message: AgentChatMessage {
                role: "assistant".to_owned(),
                content: Some(text.to_owned()),
                tool_calls: None,
                tool_call_id: None,
            },
        }],
        usage: Some(ChatUsage {
            prompt_tokens: total_tokens.saturating_sub(2),
            completion_tokens: 2,
            total_tokens,
        }),
        model: Some("scripted-model".to_owned()),
    }
}

fn config(session_path: PathBuf) -> AgentRuntimeConfig {
    let mut config =
        AgentRuntimeConfig::new("http://127.0.0.1:8080/v1", "scripted-model", session_path);
    config.allowed_tools = Some(vec!["list_projects".to_owned()]);
    config.temperature = Some(0.0);
    config.context_token_budget = 512;
    config.actor_id = Some("agent-test".to_owned());
    config.timeout_ms = 5_000;
    config
}

#[test]
fn runtime_tool_loop_uses_host_gateway_and_completes_session(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-runtime-loop")?;
    let service = service(&workspace);
    let (project_id, revision_id) = create_project(&service, "agent-runtime-loop-project")?;
    create_run(
        &service,
        "run-loop",
        &project_id,
        &revision_id,
        AgentRunMode::Assisted,
        limits(20, 100_000),
    )?;
    let session_path = workspace.path.join("agent-run-loop.json");
    let mut config = config(session_path.clone());
    let mut transport = ScriptedTransport::new(vec![
        tool_response(
            "list_projects",
            r#"{"workspace_id":"default","actor_id":"agent-test"}"#,
            7,
        ),
        final_response("The project is Agent Runtime Project.", 5),
    ]);
    let mut host =
        |request: HostRequest| -> CoreResult<HostResponse> { Ok(service.handle(request)) };
    let outcome = run_agent_loop_with_transport(
        &mut host,
        &mut transport,
        "run-loop",
        Some("List projects and report the project name."),
        &config,
    )?;
    assert_eq!(outcome.run.status, AgentRunStatus::Completed);
    assert_eq!(outcome.run.stop_reason, None);
    assert!(outcome
        .final_text
        .as_deref()
        .is_some_and(|text| !text.trim().is_empty()));
    let real_session: Value = serde_json::from_slice(&std::fs::read(&config.session_path)?)?;
    assert!(real_session["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .any(|message| {
            message["role"] == "tool"
                && message["content"]
                    .as_str()
                    .is_some_and(|content| content.contains("Agent Runtime Project"))
        }));
    assert_eq!(outcome.run.tool_calls.len(), 1);
    assert_eq!(outcome.run.tool_calls[0].tool_name, "list_projects");
    assert!(outcome.run.tool_calls[0].succeeded);
    assert!(outcome.run.usage.cost_units >= 12);
    let session: Value = serde_json::from_slice(&std::fs::read(&session_path)?)?;
    assert!(session["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .any(|message| message["role"] == "tool"));
    assert_eq!(
        session["final_text"],
        "The project is Agent Runtime Project."
    );
    // The session keeps the persisted mode whitelist; assisted mode does not
    // expose adoption tools by default.
    assert!(!session["allowed_tools"]
        .as_array()
        .expect("allowed tools")
        .iter()
        .any(|tool| tool == "adopt_proposal"));
    config.resume = true;
    // Re-running a completed run is idempotent and never calls the model.
    let mut empty = ScriptedTransport::new(Vec::new());
    let completed =
        run_agent_loop_with_transport(&mut host, &mut empty, "run-loop", None, &config)?;
    assert_eq!(completed.run.status, AgentRunStatus::Completed);
    Ok(())
}

#[test]
fn runtime_budget_stop_and_assisted_authorization_stop_are_safe(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-runtime-stop")?;
    let service = service(&workspace);
    let (project_id, revision_id) = create_project(&service, "agent-runtime-stop-project")?;
    let mut host =
        |request: HostRequest| -> CoreResult<HostResponse> { Ok(service.handle(request)) };

    create_run(
        &service,
        "run-budget",
        &project_id,
        &revision_id,
        AgentRunMode::Assisted,
        limits(20, 1),
    )?;
    let budget_session = workspace.path.join("agent-run-budget.json");
    let mut budget_config = config(budget_session.clone());
    let mut budget_transport = ScriptedTransport::new(vec![tool_response(
        "list_projects",
        r#"{"workspace_id":"default","actor_id":"agent-test"}"#,
        5,
    )]);
    let outcome = run_agent_loop_with_transport(
        &mut host,
        &mut budget_transport,
        "run-budget",
        Some("List projects."),
        &budget_config,
    )?;
    assert_eq!(outcome.run.status, AgentRunStatus::Stopped);
    assert_eq!(
        outcome.run.stop_reason,
        Some(AgentRunStopReason::MaxCostUnits)
    );
    assert!(outcome.run.tool_calls.is_empty());
    let session: Value = serde_json::from_slice(&std::fs::read(&budget_session)?)?;
    assert!(session["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .any(|message| message["role"] == "assistant" && message.get("tool_calls").is_some()));
    assert!(!session["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .any(|message| message["role"] == "tool"));

    create_run(
        &service,
        "run-assisted-stop",
        &project_id,
        &revision_id,
        AgentRunMode::Assisted,
        limits(20, 100_000),
    )?;
    let assisted_session = workspace.path.join("agent-run-assisted.json");
    budget_config = config(assisted_session.clone());
    budget_config.allowed_tools = Some(vec!["adopt_proposal".to_owned()]);
    let mut assisted_transport =
        ScriptedTransport::new(vec![tool_response("adopt_proposal", "{}", 5)]);
    let outcome = run_agent_loop_with_transport(
        &mut host,
        &mut assisted_transport,
        "run-assisted-stop",
        Some("Adopt the proposal."),
        &budget_config,
    )?;
    assert_eq!(outcome.run.status, AgentRunStatus::Stopped);
    assert_eq!(
        outcome.run.stop_reason,
        Some(AgentRunStopReason::PermissionDenied)
    );
    assert!(outcome.run.tool_calls.is_empty());
    assert_eq!(outcome.run.pending_items.len(), 1);
    assert!(matches!(
        &outcome.run.pending_items[0],
        autov_contracts::agent_run::AgentRunPendingItem::AuthorizationRequired { tool_name }
            if tool_name == "adopt_proposal"
    ));
    let session: Value = serde_json::from_slice(&std::fs::read(&assisted_session)?)?;
    assert!(session["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .any(|message| {
            message["role"] == "tool"
                && message["content"]
                    .as_str()
                    .is_some_and(|content| content.contains("authorization_required"))
        }));
    Ok(())
}

#[test]
fn runtime_interrupt_then_resume_continues_persisted_session(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-runtime-resume")?;
    let service = service(&workspace);
    let (project_id, revision_id) = create_project(&service, "agent-runtime-resume-project")?;
    create_run(
        &service,
        "run-resume",
        &project_id,
        &revision_id,
        AgentRunMode::Assisted,
        limits(20, 100_000),
    )?;
    let session_path = workspace.path.join("agent-run-resume.json");
    let mut config = config(session_path);
    let mut transport = ScriptedTransport::new(vec![
        tool_response(
            "list_projects",
            r#"{"workspace_id":"default","actor_id":"agent-test"}"#,
            7,
        ),
        final_response("Resumed answer from the persisted session.", 5),
    ]);
    let mut interrupted = false;
    let run_id_for_interrupt = "run-resume".to_owned();
    let mut host = |request: HostRequest| -> CoreResult<HostResponse> {
        let is_invoke = matches!(&request, HostRequest::InvokeAgentTool { .. });
        let response = service.handle(request);
        if is_invoke && !interrupted {
            interrupted = true;
            let interrupted = service.handle(HostRequest::InterruptAgentRun {
                run_id: run_id_for_interrupt.clone(),
            });
            let HostResponse::AgentRunInterrupted(outcome) = interrupted else {
                return Err(CoreError::new(
                    ErrorCode::Internal,
                    "test could not interrupt the run",
                ));
            };
            if !outcome.recovery.cancel_job_ids.is_empty() {
                return Err(CoreError::new(
                    ErrorCode::Internal,
                    "interrupt must not cancel jobs",
                ));
            }
        }
        Ok(response)
    };
    let outcome = run_agent_loop_with_transport(
        &mut host,
        &mut transport,
        "run-resume",
        Some("List projects and report the name."),
        &config,
    )?;
    assert_eq!(outcome.run.status, AgentRunStatus::Interrupted);
    assert_eq!(outcome.run.tool_calls.len(), 1);
    let session: Value = serde_json::from_slice(&std::fs::read(&config.session_path)?)?;
    assert!(session["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .any(|message| message["role"] == "tool"));
    config.resume = true;
    let resumed =
        run_agent_loop_with_transport(&mut host, &mut transport, "run-resume", None, &config)?;
    assert_eq!(resumed.run.status, AgentRunStatus::Completed);
    assert_eq!(
        resumed.final_text.as_deref(),
        Some("Resumed answer from the persisted session.")
    );
    assert_eq!(resumed.run.tool_calls.len(), 1);
    Ok(())
}

#[test]
fn runtime_thresholds_and_manual_mode_are_enforced() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-runtime-thresholds")?;
    let service = service(&workspace);
    let (project_id, revision_id) = create_project(&service, "agent-runtime-thresholds-project")?;
    let mut host =
        |request: HostRequest| -> CoreResult<HostResponse> { Ok(service.handle(request)) };

    create_run(
        &service,
        "run-failures",
        &project_id,
        &revision_id,
        AgentRunMode::Assisted,
        AgentRunLimits {
            max_steps: 10,
            max_elapsed_ms: 60_000,
            max_cost_units: 100_000,
            max_consecutive_failures: 2,
        },
    )?;
    let failure_config = config(workspace.path.join("failures.json"));
    let mut failing = FailingTransport { calls: 0 };
    let outcome = run_agent_loop_with_transport(
        &mut host,
        &mut failing,
        "run-failures",
        Some("List projects."),
        &failure_config,
    )?;
    assert_eq!(outcome.run.status, AgentRunStatus::Stopped);
    assert_eq!(
        outcome.run.stop_reason,
        Some(AgentRunStopReason::ConsecutiveFailures)
    );
    assert_eq!(failing.calls, 2);

    create_run(
        &service,
        "run-steps",
        &project_id,
        &revision_id,
        AgentRunMode::Assisted,
        AgentRunLimits {
            max_steps: 1,
            max_elapsed_ms: 60_000,
            max_cost_units: 100_000,
            max_consecutive_failures: 3,
        },
    )?;
    let mut step_config = config(workspace.path.join("steps.json"));
    let mut step_transport = ScriptedTransport::new(vec![tool_response(
        "list_projects",
        r#"{"workspace_id":"default","actor_id":"agent-test"}"#,
        2,
    )]);
    let outcome = run_agent_loop_with_transport(
        &mut host,
        &mut step_transport,
        "run-steps",
        Some("List projects."),
        &step_config,
    )?;
    assert_eq!(outcome.run.status, AgentRunStatus::Stopped);
    assert_eq!(outcome.run.stop_reason, Some(AgentRunStopReason::MaxSteps));
    assert!(outcome.run.tool_calls.is_empty());

    create_run(
        &service,
        "run-time",
        &project_id,
        &revision_id,
        AgentRunMode::Assisted,
        AgentRunLimits {
            max_steps: 10,
            max_elapsed_ms: 1,
            max_cost_units: 100_000,
            max_consecutive_failures: 3,
        },
    )?;
    step_config = config(workspace.path.join("time.json"));
    let mut delayed = DelayedTransport {
        delay: Duration::from_millis(5),
        response: Some(final_response("Budget-stopped final answer.", 3)),
    };
    let outcome = run_agent_loop_with_transport(
        &mut host,
        &mut delayed,
        "run-time",
        Some("Answer briefly."),
        &step_config,
    )?;
    assert_eq!(outcome.run.status, AgentRunStatus::Stopped);
    assert_eq!(
        outcome.run.stop_reason,
        Some(AgentRunStopReason::MaxElapsedMs)
    );
    assert_eq!(
        outcome.final_text.as_deref(),
        Some("Budget-stopped final answer.")
    );

    create_run(
        &service,
        "run-manual",
        &project_id,
        &revision_id,
        AgentRunMode::Manual,
        limits(10, 100_000),
    )?;
    let manual_config = config(workspace.path.join("manual.json"));
    let mut empty = ScriptedTransport::new(Vec::new());
    let error = run_agent_loop_with_transport(
        &mut host,
        &mut empty,
        "run-manual",
        Some("Do not autonomously call tools."),
        &manual_config,
    )
    .expect_err("manual mode must not start the autonomous runtime");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert!(error.message.contains("manual mode"));
    Ok(())
}

#[test]
fn runtime_inflight_cancel_aborts_loopback_request_without_assistant_output(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("agent-runtime-inflight")?;
    let service = service(&workspace);
    let (project_id, revision_id) = create_project(&service, "agent-runtime-inflight-project")?;
    create_run(
        &service,
        "run-inflight",
        &project_id,
        &revision_id,
        AgentRunMode::Assisted,
        limits(20, 100_000),
    )?;

    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    let (started_tx, started_rx) = mpsc::channel::<()>();
    let release = Arc::new(AtomicBool::new(false));
    let release_for_server = Arc::clone(&release);
    let server = std::thread::spawn(move || -> Result<(), String> {
        let accept_deadline = Instant::now() + Duration::from_secs(10);
        let mut stream = loop {
            if release_for_server.load(Ordering::SeqCst) {
                return Ok(());
            }
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= accept_deadline {
                        return Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => return Err(error.to_string()),
            }
        };
        if let Err(error) = stream.set_read_timeout(Some(Duration::from_secs(5))) {
            return Err(error.to_string());
        }
        let mut received = Vec::new();
        let mut buffer = [0_u8; 4096];
        while !received.windows(4).any(|window| window == b"\r\n\r\n") {
            match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => received.extend_from_slice(&buffer[..count]),
                Err(error) => return Err(error.to_string()),
            }
        }
        let _ = started_tx.send(());
        while !release_for_server.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    });

    let cancel_service = service.clone();
    let cancel = std::thread::spawn(move || -> Result<(), String> {
        if started_rx.recv_timeout(Duration::from_secs(5)).is_err() {
            return Err("runtime did not issue the model request".to_owned());
        }
        match cancel_service.handle(HostRequest::CancelAgentRun {
            run_id: "run-inflight".to_owned(),
        }) {
            HostResponse::AgentRun(Some(run))
                if run.status == AgentRunStatus::Stopped
                    && run.stop_reason == Some(AgentRunStopReason::Cancelled) =>
            {
                Ok(())
            }
            other => Err(format!("unexpected cancel response: {other:?}")),
        }
    });

    let endpoint = format!("http://127.0.0.1:{port}/v1");
    let mut inflight_config = config(workspace.path.join("inflight.json"));
    inflight_config.endpoint = endpoint.clone();
    inflight_config.timeout_ms = 10_000;
    let mut host =
        |request: HostRequest| -> CoreResult<HostResponse> { Ok(service.handle(request)) };
    let started = Instant::now();
    let outcome = run_agent_loop_with_transport(
        &mut host,
        &mut autov_app::agent_runtime::LoopbackChatTransport::new(&endpoint, 10_000)?,
        "run-inflight",
        Some("Wait for a model response."),
        &inflight_config,
    );
    let elapsed = started.elapsed();
    release.store(true, Ordering::SeqCst);
    server
        .join()
        .map_err(|_| "server thread panicked".to_owned())??;
    cancel
        .join()
        .map_err(|_| "cancel thread panicked".to_owned())??;
    let outcome = outcome?;
    assert_eq!(outcome.run.status, AgentRunStatus::Stopped);
    assert_eq!(outcome.run.stop_reason, Some(AgentRunStopReason::Cancelled));
    assert!(
        elapsed < Duration::from_secs(3),
        "in-flight cancel should abort promptly, elapsed={elapsed:?}"
    );
    assert_eq!(outcome.final_text, None);
    let session: Value = serde_json::from_slice(&std::fs::read(&inflight_config.session_path)?)?;
    assert!(!session["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .any(|message| message["role"] == "assistant"));
    Ok(())
}

// Real local model test. Requires the selected G08 runtime inputs outside the
// repository; skipped explicitly when they are not configured.
#[test]
fn real_qwen_runtime_executes_tools_enforces_budget_and_stops_assisted_adoption(
) -> Result<(), Box<dyn std::error::Error>> {
    let server_path = std::env::var_os("AUTOV_LLAMA_SERVER").map(PathBuf::from);
    let model_path = std::env::var_os("AUTOV_LLM_MODEL").map(PathBuf::from);
    let (Some(server_path), Some(model_path)) = (server_path, model_path) else {
        eprintln!("not_run: AUTOV_LLAMA_SERVER/AUTOV_LLM_MODEL are not set");
        return Ok(());
    };
    if !server_path.is_file() || !model_path.is_file() {
        eprintln!("not_run: configured llama-server or model file is missing");
        return Ok(());
    }
    let port = free_port()?;
    let mut server = LlamaServerGuard {
        child: Command::new(&server_path)
            .arg("-m")
            .arg(&model_path)
            .args([
                "--host",
                "127.0.0.1",
                "--port",
                &port.to_string(),
                "--ctx-size",
                "4096",
                "--threads",
                "4",
                "--no-webui",
                "--jinja",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?,
    };
    wait_for_health(port, &mut server.child)?;
    let workspace = TestDir::new("agent-runtime-real-qwen")?;
    let service = service(&workspace);
    let (project_id, revision_id) = create_project(&service, "agent-runtime-real-project")?;
    let endpoint = format!("http://127.0.0.1:{port}/v1");
    let model = "qwen2.5-1.5b-instruct";

    create_run(
        &service,
        "run-real-tool",
        &project_id,
        &revision_id,
        AgentRunMode::Assisted,
        limits(20, 100_000),
    )?;
    let mut config = AgentRuntimeConfig::new(
        endpoint.clone(),
        model,
        workspace.path.join("real-tool.json"),
    );
    config.allowed_tools = Some(vec!["list_projects".to_owned()]);
    config.force_initial_tool_call = true;
    config.max_response_tokens = Some(256);
    config.temperature = Some(0.0);
    config.context_token_budget = 512;
    config.actor_id = Some("agent-test".to_owned());
    config.timeout_ms = 120_000;
    let mut host =
        |request: HostRequest| -> CoreResult<HostResponse> { Ok(service.handle(request)) };
    let outcome = run_agent_loop_with_transport(
        &mut host,
        &mut autov_app::agent_runtime::LoopbackChatTransport::new(&endpoint, 120_000)?,
        "run-real-tool",
        Some("Call the list_projects tool with arguments workspace_id='default' and actor_id='agent-test', then report the project name from the tool result."),
        &config,
    )?;
    assert_eq!(outcome.run.status, AgentRunStatus::Completed);
    assert_eq!(outcome.run.tool_calls.len(), 1);
    assert_eq!(outcome.run.tool_calls[0].tool_name, "list_projects");
    assert!(outcome.run.tool_calls[0].succeeded);
    assert!(outcome.run.usage.cost_units > 0);
    assert!(outcome
        .final_text
        .as_deref()
        .is_some_and(|text| !text.trim().is_empty()));
    let real_session: Value = serde_json::from_slice(&std::fs::read(&config.session_path)?)?;
    assert!(real_session["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .any(|message| {
            message["role"] == "tool"
                && message["content"]
                    .as_str()
                    .is_some_and(|content| content.contains("Agent Runtime Project"))
        }));

    create_run(
        &service,
        "run-real-budget",
        &project_id,
        &revision_id,
        AgentRunMode::Assisted,
        limits(20, 1),
    )?;
    let mut budget_config = AgentRuntimeConfig::new(
        endpoint.clone(),
        model,
        workspace.path.join("real-budget.json"),
    );
    budget_config.allowed_tools = Some(vec!["list_projects".to_owned()]);
    budget_config.force_initial_tool_call = true;
    budget_config.max_response_tokens = Some(128);
    budget_config.temperature = Some(0.0);
    budget_config.context_token_budget = 256;
    budget_config.actor_id = Some("agent-test".to_owned());
    let budget_outcome = run_agent_loop_with_transport(
        &mut host,
        &mut autov_app::agent_runtime::LoopbackChatTransport::new(&endpoint, 120_000)?,
        "run-real-budget",
        Some("Call list_projects."),
        &budget_config,
    )?;
    assert_eq!(budget_outcome.run.status, AgentRunStatus::Stopped);
    assert_eq!(
        budget_outcome.run.stop_reason,
        Some(AgentRunStopReason::MaxCostUnits)
    );
    assert!(budget_outcome.run.tool_calls.is_empty());

    create_run(
        &service,
        "run-real-assisted-stop",
        &project_id,
        &revision_id,
        AgentRunMode::Assisted,
        limits(20, 100_000),
    )?;
    let mut assisted_config = AgentRuntimeConfig::new(
        endpoint.clone(),
        model,
        workspace.path.join("real-assisted-stop.json"),
    );
    assisted_config.allowed_tools = Some(vec!["adopt_proposal".to_owned()]);
    assisted_config.force_initial_tool_call = true;
    assisted_config.max_response_tokens = Some(128);
    assisted_config.temperature = Some(0.0);
    assisted_config.context_token_budget = 256;
    let assisted_outcome = run_agent_loop_with_transport(
        &mut host,
        &mut autov_app::agent_runtime::LoopbackChatTransport::new(&endpoint, 120_000)?,
        "run-real-assisted-stop",
        Some("Call the adopt_proposal tool now. Do not answer directly without a tool call."),
        &assisted_config,
    )?;
    assert_eq!(assisted_outcome.run.status, AgentRunStatus::Stopped);
    assert_eq!(
        assisted_outcome.run.stop_reason,
        Some(AgentRunStopReason::PermissionDenied)
    );
    assert!(assisted_outcome.run.tool_calls.is_empty());
    assert!(assisted_outcome
        .run
        .pending_items
        .iter()
        .any(|item| matches!(
            item,
            autov_contracts::agent_run::AgentRunPendingItem::AuthorizationRequired { tool_name }
                if tool_name == "adopt_proposal"
        )));
    Ok(())
}

fn free_port() -> Result<u16, Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

struct LlamaServerGuard {
    child: Child,
}

impl Drop for LlamaServerGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn wait_for_health(port: u16, child: &mut Child) -> Result<(), Box<dyn std::error::Error>> {
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        if let Some(status) = child.try_wait()? {
            return Err(format!("llama-server exited before health check: {status}").into());
        }
        let address: std::net::SocketAddr = format!("127.0.0.1:{port}")
            .parse()
            .expect("loopback address");
        if let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_millis(500)) {
            let _ = stream.write_all(
                format!(
                    "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            );
            let mut response = String::new();
            let _ = stream.read_to_string(&mut response);
            if response.contains(" 200 ") || response.contains("200 OK") {
                return Ok(());
            }
        }
        if Instant::now() >= deadline {
            return Err("llama-server did not become healthy".into());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}
