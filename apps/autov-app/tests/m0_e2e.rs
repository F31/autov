use autov_app::files::font_resource;
use autov_contracts::api::{
    CreateProbePlanRequest, CreateProductionPlanRequest, HostHandshakeRequest, HostRequest,
    HostResponse, StartJobRequest, HOST_PROTOCOL_VERSION,
};
use autov_contracts::ids::{JobId, ProjectId, WorkspaceId};
use autov_contracts::job::{Job, JobState};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, VideoGoalSpec,
};
use autov_contracts::time::Fps;
use autov_kernel::{ClientConfig, HostClient};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct HostGuard {
    child: Child,
    workspace: PathBuf,
}

impl Drop for HostGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.workspace);
    }
}

fn unique_workspace() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let millis = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let path = std::env::temp_dir().join(format!("autov-e2e-{}-{millis}", std::process::id()));
    std::fs::create_dir_all(&path)?;
    Ok(path)
}

fn connect(workspace: &Path) -> Result<HostClient, Box<dyn std::error::Error>> {
    let handshake = HostHandshakeRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        protocol_version: HOST_PROTOCOL_VERSION,
        expected_instance_epoch: None,
    };
    let config = ClientConfig {
        connect_timeout: Duration::from_millis(300),
        ..ClientConfig::default()
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match HostClient::connect(workspace, &handshake, config) {
            Ok(client) => return Ok(client),
            Err(error) if Instant::now() >= deadline => return Err(Box::new(error)),
            Err(_) => std::thread::sleep(Duration::from_millis(150)),
        }
    }
}

fn wait_for_job(
    client: &mut HostClient,
    job_id: &JobId,
) -> Result<Job, Box<dyn std::error::Error>> {
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        let response = client.request(&HostRequest::GetJob {
            job_id: job_id.clone(),
        })?;
        match response {
            HostResponse::Job(Some(job)) if job.state.is_terminal() => return Ok(job),
            HostResponse::Job(Some(_)) => {}
            HostResponse::Job(None) => return Err("job disappeared".into()),
            HostResponse::Error(error) => return Err(Box::new(error)),
            other => {
                return Err(format!(
                    "unexpected host response while waiting: {}",
                    serde_json::to_string(&other)?
                )
                .into())
            }
        }
        if Instant::now() >= deadline {
            return Err("timed out waiting for the job".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn start_and_wait(
    client: &mut HostClient,
    plan_id: autov_contracts::ids::PlanId,
    key: &str,
) -> Result<Job, Box<dyn std::error::Error>> {
    let response = client.request(&HostRequest::StartJob(StartJobRequest {
        plan_id,
        actor: "e2e".to_owned(),
        idempotency_key: key.to_owned(),
        grant_ids: Vec::new(),
    }))?;
    let started = match response {
        HostResponse::JobStarted(started) => started,
        HostResponse::Error(error) => return Err(Box::new(error)),
        other => {
            return Err(format!(
                "unexpected start response: {}",
                serde_json::to_string(&other)?
            )
            .into())
        }
    };
    wait_for_job(client, &started.job.job_id)
}

#[test]
fn m0_slice_runs_through_real_host_ipc_sqlite_blob_skia_and_ffmpeg() {
    let Some(ffmpeg) = std::env::var_os("AUTOV_FFMPEG") else {
        eprintln!("not_run: AUTOV_FFMPEG is not set");
        return;
    };
    let font_path = std::env::var_os("AUTOV_FONT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Windows/Fonts/NotoSansSC-VF.ttf"));
    if !font_path.is_file() {
        eprintln!(
            "not_run: Noto Sans SC font is not available at {}; set AUTOV_FONT_PATH",
            font_path.display()
        );
        return;
    }
    let workspace = unique_workspace().expect("temporary workspace");
    let host_exe = env!("CARGO_BIN_EXE_autov-core-host");
    let mut command = Command::new(host_exe);
    command.env("AUTOV_WORKER", env!("CARGO_BIN_EXE_autov-worker"));
    if let Some(ffprobe) = std::env::var_os("AUTOV_FFPROBE") {
        command.env("AUTOV_FFPROBE", ffprobe);
    }
    command
        .arg("--workspace")
        .arg(&workspace)
        .env("AUTOV_FFMPEG", ffmpeg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = command.spawn().expect("spawn Core Host");
    let _guard = HostGuard {
        child,
        workspace: workspace.clone(),
    };
    let mut client = connect(&workspace).expect("connect to Core Host");
    let info = client
        .request(&HostRequest::Info)
        .expect("host info request");
    match info {
        HostResponse::Info(info) => {
            assert_eq!(info.protocol_version, HOST_PROTOCOL_VERSION);
            assert_eq!(
                info.workspace_id,
                WorkspaceId::default_workspace().expect("workspace")
            );
            assert!(info.instance_epoch >= 1);
        }
        other => panic!("unexpected info response: {other:?}"),
    }

    let project_id = ProjectId::new("project-e2e").expect("project id");
    let project = match client
        .request(&HostRequest::ProjectCreate(Box::new(
            CreateProjectRequest {
                workspace_id: WorkspaceId::default_workspace().expect("workspace"),
                project_id: Some(project_id.clone()),
                name: "M0 E2E".to_owned(),
                goal: VideoGoalSpec::new("M0 E2E"),
                initial_composition: None,
                actor: "e2e".to_owned(),
            },
        )))
        .expect("project create")
    {
        HostResponse::ProjectCreated(result) => result,
        HostResponse::Error(error) => panic!("project create failed: {error}"),
        other => panic!("unexpected project create response: {other:?}"),
    };
    let commands_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m0-demo-commands.json");
    let commands_bytes = std::fs::read(&commands_path).expect("demo command fixture");
    let commands: Vec<CompositionCommand> =
        serde_json::from_slice(&commands_bytes).expect("parse demo commands");
    let apply_response = client
        .request(&HostRequest::ApplyCommands(ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id: project.initial_revision.revision_id.clone(),
            idempotency_key: "e2e-apply-1".to_owned(),
            commands: commands.clone(),
            actor: "e2e".to_owned(),
        }))
        .expect("apply commands");
    let applied = match apply_response {
        HostResponse::CommandsApplied(result) => result,
        HostResponse::Error(error) => panic!("apply failed: {error}"),
        other => panic!("unexpected apply response: {other:?}"),
    };
    let replay = client
        .request(&HostRequest::ApplyCommands(ApplyCommandsRequest {
            project_id,
            base_revision_id: project.initial_revision.revision_id,
            idempotency_key: "e2e-apply-1".to_owned(),
            commands,
            actor: "e2e".to_owned(),
        }))
        .expect("idempotent replay");
    match replay {
        HostResponse::CommandsApplied(result) => {
            assert_eq!(result.revision_id, applied.revision_id);
        }
        other => panic!("unexpected idempotent replay response: {other:?}"),
    }

    let font = font_resource("Noto Sans SC", &font_path.to_string_lossy()).expect("font resource");
    let plan = match client
        .request(&HostRequest::CreateProductionPlan(
            CreateProductionPlanRequest {
                project_id: project.project.project_id.clone(),
                revision_id: Some(applied.revision_id),
                fps: Fps::new(30, 1).expect("fps"),
                fonts: vec![font],
                video_codec: None,
            },
        ))
        .expect("create production plan")
    {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => panic!("production plan failed: {error}"),
        other => panic!("unexpected plan response: {other:?}"),
    };
    let job = start_and_wait(&mut client, plan.plan_id, "e2e-render-1").expect("render job");
    assert_eq!(
        job.state,
        JobState::Succeeded,
        "terminal reason: {:?}",
        job.terminal_reason
    );
    assert_eq!(job.progress.completed_nodes, 2);
    let result = match client
        .request(&HostRequest::GetJobResult {
            job_id: job.job_id.clone(),
        })
        .expect("job result")
    {
        HostResponse::JobResult(result) => result,
        HostResponse::Error(error) => panic!("job result failed: {error}"),
        other => panic!("unexpected job result response: {other:?}"),
    };
    assert_eq!(result.artifacts.len(), 1);
    let video = &result.artifacts[0];
    assert_eq!(video.artifact.media_type, "video/mp4");
    assert!(video.artifact.byte_len > 1_000);
    assert!(Path::new(&video.path).is_file());

    let probe_plan = match client
        .request(&HostRequest::CreateProbePlan(CreateProbePlanRequest {
            source_path: video.path.clone(),
        }))
        .expect("create probe plan")
    {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => panic!("probe plan failed: {error}"),
        other => panic!("unexpected probe plan response: {other:?}"),
    };
    assert!(matches!(
        probe_plan.contract.scope,
        autov_contracts::plan::PlanScope::Workspace { .. }
    ));
    let probe_job =
        start_and_wait(&mut client, probe_plan.plan_id, "e2e-probe-1").expect("probe job");
    assert_eq!(probe_job.state, JobState::Succeeded);
    assert_eq!(probe_job.kind, autov_contracts::job::JobKind::Operation);
}
