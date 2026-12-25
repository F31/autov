use autov_app::files::font_resource;
use autov_contracts::api::{
    CreateProductionPlanRequest, HostHandshakeRequest, HostRequest, HostResponse,
    PreviewFrameRequest, StartJobRequest, HOST_PROTOCOL_VERSION,
};
use autov_contracts::content::ArtifactKind;
use autov_contracts::ids::{JobId, ProjectId, WorkspaceId};
use autov_contracts::job::{Job, JobKind, JobState};
use autov_contracts::plan::{OperationKind, PlanBody, PlanPurpose};
use autov_contracts::ports::UnitOfWork;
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
    let path = std::env::temp_dir().join(format!("autov-preview-{}-{millis}", std::process::id()));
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
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        match client.request(&HostRequest::GetJob {
            job_id: job_id.clone(),
        })? {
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
            return Err("timed out waiting for the preview job".into());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

#[test]
fn preview_frame_renders_one_png_without_touching_project_facts() {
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
    command
        .arg("--workspace")
        .arg(&workspace)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = command.spawn().expect("spawn Core Host");
    let _guard = HostGuard {
        child,
        workspace: workspace.clone(),
    };
    let mut client = connect(&workspace).expect("connect to Core Host");

    let project_id = ProjectId::new("project-preview-e2e").expect("project id");
    let project = match client
        .request(&HostRequest::ProjectCreate(Box::new(
            CreateProjectRequest {
                workspace_id: WorkspaceId::default_workspace().expect("workspace"),
                project_id: Some(project_id.clone()),
                name: "Preview E2E".to_owned(),
                goal: VideoGoalSpec::new("Preview E2E"),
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
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m0-two-scene-commands.json");
    let commands_bytes = std::fs::read(&commands_path).expect("demo command fixture");
    let commands: Vec<CompositionCommand> =
        serde_json::from_slice(&commands_bytes).expect("parse demo commands");
    let applied = match client
        .request(&HostRequest::ApplyCommands(ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id: project.initial_revision.revision_id.clone(),
            idempotency_key: "preview-e2e-apply-1".to_owned(),
            commands,
            actor: "e2e".to_owned(),
        }))
        .expect("apply commands")
    {
        HostResponse::CommandsApplied(result) => result,
        HostResponse::Error(error) => panic!("apply failed: {error}"),
        other => panic!("unexpected apply response: {other:?}"),
    };
    let project_before = match client
        .request(&HostRequest::ProjectGet {
            project_id: project_id.clone(),
        })
        .expect("project get")
    {
        HostResponse::Project(Some(project)) => {
            serde_json::to_value(project).expect("project json")
        }
        other => panic!("unexpected project response: {other:?}"),
    };

    let font = font_resource("Noto Sans SC", &font_path.to_string_lossy()).expect("font resource");
    let frame_index = 45;
    let request = PreviewFrameRequest {
        project_id: project_id.clone(),
        revision_id: applied.revision_id.clone(),
        frame_index,
        fps: Fps::new(30, 1).expect("fps"),
        fonts: vec![font],
        actor_id: "e2e".to_owned(),
        request_key: "preview-e2e-frame-45".to_owned(),
    };
    let started = match client
        .request(&HostRequest::PreviewFrame(request.clone()))
        .expect("preview frame request")
    {
        HostResponse::PreviewFrameStarted(started) => started,
        HostResponse::Error(error) => panic!("preview frame failed: {error}"),
        other => panic!("unexpected preview response: {other:?}"),
    };
    assert!(started.created);
    assert_eq!(started.frame_index, frame_index);
    let job = wait_for_job(&mut client, &started.job.job_id).expect("wait for preview job");
    assert_eq!(
        job.state,
        JobState::Succeeded,
        "terminal reason: {:?}",
        job.terminal_reason
    );
    assert_eq!(job.kind, JobKind::Operation);
    assert_eq!(job.progress.completed_nodes, 1);
    assert_eq!(job.progress.total_nodes, 1);

    let plan = match client
        .request(&HostRequest::GetPlan {
            plan_id: started.plan_id.clone(),
        })
        .expect("get plan")
    {
        HostResponse::Plan(plan) => plan,
        HostResponse::Error(error) => panic!("get plan failed: {error}"),
        other => panic!("unexpected plan response: {other:?}"),
    };
    assert_eq!(plan.contract.purpose, PlanPurpose::Preview);
    match &plan.contract.body {
        PlanBody::Operation(spec) => assert_eq!(spec.operation_kind, OperationKind::Preview),
        other => panic!("unexpected preview plan body: {other:?}"),
    }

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
    let preview = &result.artifacts[0];
    assert_eq!(preview.artifact.kind, ArtifactKind::PreviewFrame);
    assert_eq!(preview.artifact.media_type, "image/png");
    assert!(preview.artifact.byte_len > 0);
    let png = std::fs::read(&preview.path).expect("preview png bytes");
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    assert_eq!((width, height), (640, 360));

    // The preview must not change project facts, head, acceptance or delivery.
    let project_after = match client
        .request(&HostRequest::ProjectGet {
            project_id: project_id.clone(),
        })
        .expect("project get after preview")
    {
        HostResponse::Project(Some(project)) => {
            serde_json::to_value(project).expect("project json")
        }
        other => panic!("unexpected project response: {other:?}"),
    };
    assert_eq!(project_after, project_before);
    match client
        .request(&HostRequest::ListProjectAcceptanceReports {
            workspace_id: WorkspaceId::default_workspace().expect("workspace"),
            project_id: project_id.clone(),
        })
        .expect("acceptance list")
    {
        HostResponse::AcceptanceReports(reports) => assert!(reports.is_empty()),
        other => panic!("unexpected acceptance response: {other:?}"),
    }
    match client
        .request(&HostRequest::ListProjectJobs {
            workspace_id: WorkspaceId::default_workspace().expect("workspace"),
            project_id: project_id.clone(),
        })
        .expect("job list")
    {
        HostResponse::Jobs(jobs) => {
            assert_eq!(jobs.len(), 1);
            assert_eq!(jobs[0].kind, JobKind::Operation);
        }
        other => panic!("unexpected jobs response: {other:?}"),
    }

    // The derived preview artifact is discardable GC content, not a root.
    match client
        .request(&HostRequest::PreviewContentGc)
        .expect("gc preview")
    {
        HostResponse::ContentGcPreview(gc) => {
            assert!(!gc.root_hashes.contains(&preview.artifact.content_hash));
            assert!(gc
                .candidate_artifacts
                .iter()
                .any(|artifact| artifact.artifact_id == preview.artifact.artifact_id));
        }
        other => panic!("unexpected gc response: {other:?}"),
    }

    // Same request key and inputs are idempotent.
    match client
        .request(&HostRequest::PreviewFrame(request))
        .expect("idempotent preview request")
    {
        HostResponse::PreviewFrameStarted(again) => {
            assert!(!again.created);
            assert_eq!(again.plan_id, started.plan_id);
            assert_eq!(again.job.job_id, started.job.job_id);
        }
        other => panic!("unexpected idempotent response: {other:?}"),
    }

    // A different request key with identical declared dependencies must hit the
    // persistent segment cache instead of creating another preview job.
    let cache_hit_request = PreviewFrameRequest {
        project_id: project_id.clone(),
        revision_id: applied.revision_id.clone(),
        frame_index,
        fps: Fps::new(30, 1).expect("fps"),
        fonts: vec![
            font_resource("Noto Sans SC", &font_path.to_string_lossy()).expect("font resource")
        ],
        actor_id: "e2e".to_owned(),
        request_key: "preview-e2e-frame-45-cache-hit".to_owned(),
    };
    match client
        .request(&HostRequest::PreviewFrame(cache_hit_request))
        .expect("cache-hit preview request")
    {
        HostResponse::PreviewFrameStarted(again) => {
            assert!(!again.created);
            assert_eq!(again.plan_id, started.plan_id);
            assert_eq!(again.job.job_id, started.job.job_id);
            assert_eq!(again.job.state, JobState::Succeeded);
        }
        other => panic!("unexpected cache-hit response: {other:?}"),
    }
    match client
        .request(&HostRequest::ListProjectJobs {
            workspace_id: WorkspaceId::default_workspace().expect("workspace"),
            project_id: project_id.clone(),
        })
        .expect("job list after cache hit")
    {
        HostResponse::Jobs(jobs) => assert_eq!(jobs.len(), 1),
        other => panic!("unexpected jobs response after cache hit: {other:?}"),
    }

    let database_path = workspace.join(".autov").join("autov.db");
    let mut unit_of_work = autov_infra::SqliteUnitOfWork::open(&database_path)
        .expect("open workspace database for cache audit");
    let records: Vec<autov_contracts::job::ExecutionRecord> = {
        let mut records = Vec::new();
        unit_of_work
            .transaction(&mut |repositories| {
                records = repositories
                    .execution_records()
                    .list_execution_records(&started.job.job_id)?;
                Ok(())
            })
            .expect("read execution records");
        records
    };
    assert_eq!(
        records
            .iter()
            .filter(|record| record.actual_cache_hit)
            .count(),
        1
    );
    assert_eq!(
        records
            .iter()
            .filter(|record| !record.actual_cache_hit)
            .count(),
        1
    );
    assert!(records
        .iter()
        .all(|record| record.job_id == started.job.job_id));

    // A different frame index is a different declared RenderSpec key and must miss.
    let changed_frame_request = PreviewFrameRequest {
        project_id: project_id.clone(),
        revision_id: applied.revision_id.clone(),
        frame_index: frame_index + 1,
        fps: Fps::new(30, 1).expect("fps"),
        fonts: vec![
            font_resource("Noto Sans SC", &font_path.to_string_lossy()).expect("font resource")
        ],
        actor_id: "e2e".to_owned(),
        request_key: "preview-e2e-frame-46-cache-miss".to_owned(),
    };
    let changed_started = match client
        .request(&HostRequest::PreviewFrame(changed_frame_request))
        .expect("changed-frame preview request")
    {
        HostResponse::PreviewFrameStarted(started) => started,
        other => panic!("unexpected changed-frame response: {other:?}"),
    };
    assert!(changed_started.created);
    assert_ne!(changed_started.job.job_id, started.job.job_id);
    let changed_job = wait_for_job(&mut client, &changed_started.job.job_id)
        .expect("wait for changed-frame preview");
    assert_eq!(changed_job.state, JobState::Succeeded);
    match client
        .request(&HostRequest::ListProjectJobs {
            workspace_id: WorkspaceId::default_workspace().expect("workspace"),
            project_id: project_id.clone(),
        })
        .expect("job list after changed-frame miss")
    {
        HostResponse::Jobs(jobs) => assert_eq!(jobs.len(), 2),
        other => panic!("unexpected jobs after changed-frame miss: {other:?}"),
    }

    // Frames outside the primary timeline are rejected with a structured error.
    let out_of_range = PreviewFrameRequest {
        project_id: project_id.clone(),
        revision_id: applied.revision_id.clone(),
        frame_index: 999,
        fps: Fps::new(30, 1).expect("fps"),
        fonts: vec![
            font_resource("Noto Sans SC", &font_path.to_string_lossy()).expect("font resource")
        ],
        actor_id: "e2e".to_owned(),
        request_key: "preview-e2e-frame-999".to_owned(),
    };
    match client
        .request(&HostRequest::PreviewFrame(out_of_range))
        .expect("out of range request")
    {
        HostResponse::Error(error) => {
            assert_eq!(
                error.code,
                autov_contracts::error::ErrorCode::InvalidInput,
                "unexpected error: {error:?}"
            );
            assert!(
                error.message.contains("outside"),
                "message: {}",
                error.message
            );
        }
        other => panic!("out-of-range preview must fail: {other:?}"),
    }

    if std::env::var_os("AUTOV_FFMPEG").is_some() {
        let render_plan = match client
            .request(&HostRequest::CreateProductionPlan(
                CreateProductionPlanRequest {
                    project_id: project_id.clone(),
                    revision_id: Some(applied.revision_id.clone()),
                    fps: Fps::new(30, 1).expect("fps"),
                    fonts: vec![font_resource("Noto Sans SC", &font_path.to_string_lossy())
                        .expect("font resource")],
                    video_codec: None,
                },
            ))
            .expect("create production plan")
        {
            HostResponse::Plan(plan) => plan,
            other => panic!("unexpected production plan response: {other:?}"),
        };
        let node_cache_keys: Vec<String> = render_plan
            .contract
            .graph
            .nodes
            .iter()
            .filter_map(|node| {
                autov_core::segment_cache::manifest_for_node(&render_plan, &node.node_id)
                    .expect("node manifest")
            })
            .map(|manifest| manifest.cache_key().expect("node cache key"))
            .collect();
        assert!(
            node_cache_keys.len() >= 2,
            "production plan should have multiple nodes"
        );
        let mut unique_node_keys = node_cache_keys.clone();
        unique_node_keys.sort();
        unique_node_keys.dedup();
        assert_eq!(unique_node_keys.len(), node_cache_keys.len());
        let render_node_count = render_plan
            .contract
            .graph
            .nodes
            .iter()
            .filter(|node| {
                matches!(
                    &node.parameters,
                    autov_contracts::plan::NodeParameters::RenderScene2D { .. }
                )
            })
            .count();
        assert_eq!(
            render_node_count, 2,
            "two scene placements must produce two render segments"
        );
        let whole_plan_key = autov_core::segment_cache::manifest_from_production_plan(&render_plan)
            .expect("whole plan manifest")
            .expect("render node")
            .cache_key()
            .expect("whole plan cache key");
        assert!(node_cache_keys.iter().all(|key| key != &whole_plan_key));
        let render_started = match client
            .request(&HostRequest::StartProduction(StartJobRequest {
                plan_id: render_plan.plan_id.clone(),
                actor: "e2e".to_owned(),
                idempotency_key: "e2e-render-cache-miss".to_owned(),
                grant_ids: Vec::new(),
            }))
            .expect("start production")
        {
            HostResponse::JobStarted(started) => started,
            other => panic!("unexpected start-production response: {other:?}"),
        };
        assert!(render_started.created);
        let render_job =
            wait_for_job(&mut client, &render_started.job.job_id).expect("wait for production job");
        assert_eq!(
            render_job.state,
            JobState::Succeeded,
            "terminal reason: {:?}",
            render_job.terminal_reason
        );
        let render_result = match client
            .request(&HostRequest::GetJobResult {
                job_id: render_job.job_id.clone(),
            })
            .expect("production job result")
        {
            HostResponse::JobResult(result) => result,
            other => panic!("unexpected production result: {other:?}"),
        };
        assert!(render_result
            .artifacts
            .iter()
            .any(|view| view.artifact.kind == ArtifactKind::RenderedVideo));

        let render_plan_again = match client
            .request(&HostRequest::CreateProductionPlan(
                CreateProductionPlanRequest {
                    project_id: project_id.clone(),
                    revision_id: Some(applied.revision_id.clone()),
                    fps: Fps::new(30, 1).expect("fps"),
                    fonts: vec![font_resource("Noto Sans SC", &font_path.to_string_lossy())
                        .expect("font resource")],
                    video_codec: None,
                },
            ))
            .expect("create production plan again")
        {
            HostResponse::Plan(plan) => plan,
            other => panic!("unexpected production plan response: {other:?}"),
        };
        let render_hit = match client
            .request(&HostRequest::StartProduction(StartJobRequest {
                plan_id: render_plan_again.plan_id.clone(),
                actor: "e2e".to_owned(),
                idempotency_key: "e2e-render-cache-hit".to_owned(),
                grant_ids: Vec::new(),
            }))
            .expect("start production cache hit")
        {
            HostResponse::JobStarted(started) => started,
            other => panic!("unexpected start-production hit response: {other:?}"),
        };
        assert!(!render_hit.created);
        assert_eq!(render_hit.job.job_id, render_started.job.job_id);
        assert_eq!(render_hit.job.state, JobState::Succeeded);

        let changed = match client
            .request(&HostRequest::ApplyCommands(ApplyCommandsRequest {
                project_id: project_id.clone(),
                base_revision_id: applied.revision_id.clone(),
                idempotency_key: "e2e-change-scene2".to_owned(),
                commands: vec![CompositionCommand::SetLayerOpacity {
                    scene_id: autov_contracts::ids::SceneId::new("scene-2").expect("scene id"),
                    layer_id: autov_contracts::ids::LayerId::new("card-2").expect("layer id"),
                    opacity: 0.5,
                }],
                actor: "e2e".to_owned(),
            }))
            .expect("apply scene2 opacity change")
        {
            HostResponse::CommandsApplied(result) => result,
            other => panic!("unexpected scene2 change response: {other:?}"),
        };
        let changed_plan = match client
            .request(&HostRequest::CreateProductionPlan(
                CreateProductionPlanRequest {
                    project_id: project_id.clone(),
                    revision_id: Some(changed.revision_id.clone()),
                    fps: Fps::new(30, 1).expect("fps"),
                    fonts: vec![font_resource("Noto Sans SC", &font_path.to_string_lossy())
                        .expect("font resource")],
                    video_codec: None,
                },
            ))
            .expect("create changed production plan")
        {
            HostResponse::Plan(plan) => plan,
            other => panic!("unexpected changed production plan response: {other:?}"),
        };
        let changed_start = match client
            .request(&HostRequest::StartProduction(StartJobRequest {
                plan_id: changed_plan.plan_id.clone(),
                actor: "e2e".to_owned(),
                idempotency_key: "e2e-render-changed-scene2".to_owned(),
                grant_ids: Vec::new(),
            }))
            .expect("start changed production")
        {
            HostResponse::JobStarted(started) => started,
            other => panic!("unexpected changed start response: {other:?}"),
        };
        assert!(changed_start.created);
        let changed_job = wait_for_job(&mut client, &changed_start.job.job_id)
            .expect("wait for changed production");
        assert_eq!(
            changed_job.state,
            JobState::Succeeded,
            "terminal reason: {:?}",
            changed_job.terminal_reason
        );
        match client
            .request(&HostRequest::GetJobResult {
                job_id: changed_job.job_id.clone(),
            })
            .expect("changed production job result")
        {
            HostResponse::JobResult(result) => assert!(result
                .artifacts
                .iter()
                .any(|view| view.artifact.kind == ArtifactKind::RenderedVideo)),
            other => panic!("unexpected changed production result: {other:?}"),
        }
        let mut changed_uow = autov_infra::SqliteUnitOfWork::open(&database_path)
            .expect("open workspace database after changed production");
        let changed_records: Vec<autov_contracts::job::ExecutionRecord> = {
            let mut records = Vec::new();
            changed_uow
                .transaction(&mut |repositories| {
                    records = repositories
                        .execution_records()
                        .list_execution_records(&changed_job.job_id)?;
                    Ok(())
                })
                .expect("read changed production execution records");
            records
        };
        assert!(changed_records
            .iter()
            .any(|record| { record.actual_cache_hit && record.node_id.as_str() == "n1-render" }));
        assert!(changed_records.iter().any(|record| {
            !record.actual_cache_hit && record.node_id.as_str() == "n1-render-01"
        }));
        let changed_hit = changed_records
            .iter()
            .find(|record| record.actual_cache_hit && record.node_id.as_str() == "n1-render")
            .expect("scene1 cache hit record");
        assert!(!changed_hit.cache_undeclared);
        assert!(!changed_hit.observed_dependencies.is_empty());
        let changed_miss = changed_records
            .iter()
            .find(|record| !record.actual_cache_hit && record.node_id.as_str() == "n1-render-01")
            .expect("scene2 cache miss record");
        assert!(!changed_miss.cache_undeclared);
        assert!(!changed_miss.observed_dependencies.is_empty());
    }
}
