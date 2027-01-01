use autov_app::service::HostService;
use autov_contracts::api::{
    CreateAcceptanceReportRequest, ExportArtifactRequest, HostRequest, HostResponse,
    RecordAcceptanceReviewRequest,
};
use autov_contracts::capability::{
    FileSource, FontResource, MediaComposeRequest, MediaComposeResult, MediaProbeRequest,
    MediaProbeResult, RenderSpec, RenderedFrames,
};
use autov_contracts::composition::{
    Color, Layer, LayerContent, PlacementMode, TextLayer, Transform,
};
use autov_contracts::content::{Artifact, ArtifactRef, ContentHash};
use autov_contracts::delivery::{
    DeliveryStatus, PolicyStatus, ReviewDecision, ReviewStatus, TechnicalStatus,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{ArtifactId, GrantId, JobId, ProjectId, WorkspaceId};
use autov_contracts::job::{AttemptState, JobNodeAttempt, JobState};
use autov_contracts::media_cut::{MediaCutMode, MediaCutRequest};
use autov_contracts::media_ops::MediaOpRequest;
use autov_contracts::plan::{EffectKind, PlanEnvelope};
use autov_contracts::policy::{ApprovalOrigin, AuthorizationAction, GrantIssueRequest};
use autov_contracts::ports::{
    BlobStore, CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, VideoGoalSpec,
};
use autov_contracts::time::{Fps, RationalTime, TimeInterval};
use autov_core::compiler::{compile_production, ProductionCompileInput};
use autov_core::delivery::{
    create_acceptance_report, get_acceptance_report, record_acceptance_review,
};
use autov_core::plan::{
    create_media_op_plan, create_plan, create_production_plan, start_job, start_production,
};
use autov_core::policy::issue_grant;
use autov_core::project::{apply_commands, create_project, get_project, get_revision};
use autov_core::transaction::within_transaction;
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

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

    fn database(&self) -> PathBuf {
        self.path.join(".autov").join("autov.db")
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
            "acceptance test does not execute render nodes",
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
            "acceptance test does not execute probe nodes",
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
            "acceptance test does not execute compose nodes",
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

fn workspace_id() -> WorkspaceId {
    WorkspaceId::new("default").expect("workspace id")
}

fn create_scene_project(
    uow: &mut SqliteUnitOfWork,
    project_id: &ProjectId,
) -> Result<(), Box<dyn std::error::Error>> {
    let project = create_project(
        uow,
        &CreateProjectRequest {
            workspace_id: workspace_id(),
            project_id: Some(project_id.clone()),
            name: "Acceptance".to_owned(),
            goal: VideoGoalSpec::new("Acceptance"),
            initial_composition: None,
            actor: "test".to_owned(),
        },
        1_000,
    )?;
    let scene_id = autov_contracts::ids::SceneId::new("scene-1")?;
    let layer_id = autov_contracts::ids::LayerId::new("text-1")?;
    apply_commands(
        uow,
        &ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id: project.initial_revision.revision_id.clone(),
            idempotency_key: "acceptance-scene".to_owned(),
            commands: vec![
                CompositionCommand::AddScene {
                    scene_id: scene_id.clone(),
                    duration: RationalTime::new(1, 1, 1)?,
                },
                CompositionCommand::AddLayer {
                    scene_id: scene_id.clone(),
                    layer: Layer {
                        id: layer_id,
                        parent: None,
                        transform: Transform::default(),
                        opacity: 1.0,
                        content: LayerContent::Text(TextLayer {
                            text: "Acceptance".to_owned(),
                            font_family: "Noto Sans SC".to_owned(),
                            font_fallbacks: Vec::new(),
                            font_size: 32.0,
                            color: Color::opaque(255, 255, 255),
                            max_width: None,
                            line_height: None,
                        }),

                        clip_rect: None,

                        overlay_role: None,

                        overlay_target: None,
                    },
                },
                CompositionCommand::SetPrimaryPlacement {
                    placement: PlacementMode::Sequential {
                        ordered_refs: vec![scene_id],
                        constraints: Vec::new(),
                    },
                },
            ],
            actor: "test".to_owned(),
        },
        1_100,
    )?;
    Ok(())
}

fn compile_plan(
    uow: &mut SqliteUnitOfWork,
    project_id: &ProjectId,
    dir: &TestDir,
) -> Result<PlanEnvelope, Box<dyn std::error::Error>> {
    let project = get_project(uow, project_id)?.ok_or("project missing")?;
    let blobs = FileBlobStore::open(dir.path.join(".autov"))?;
    Ok(create_production_plan(
        uow,
        &blobs,
        project_id,
        Some(&project.head_revision_id),
        &ProductionCompileInput {
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,

            audio_sample_rate: None,
        },
    )?)
}

fn compile_paid_plan(
    uow: &mut SqliteUnitOfWork,
    project_id: &ProjectId,
) -> Result<PlanEnvelope, Box<dyn std::error::Error>> {
    let project = get_project(uow, project_id)?.ok_or("project missing")?;
    let revision = get_revision(uow, &project.head_revision_id)?.ok_or("revision missing")?;
    let mut contract = compile_production(
        &project,
        &revision,
        &ProductionCompileInput {
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "C:/Windows/Fonts/NotoSansSC-VF.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,

            audio_sample_rate: None,
        },
    )?;
    contract.effects.insert(EffectKind::Paid);
    contract.cost_upper_bound = 100;
    Ok(create_plan(uow, contract)?)
}

fn issue_paid_grant(
    uow: &mut SqliteUnitOfWork,
    plan: &PlanEnvelope,
) -> Result<GrantId, Box<dyn std::error::Error>> {
    let grant_id = GrantId::new("acceptance-paid-grant")?;
    issue_grant(
        uow,
        GrantIssueRequest {
            grant_id: grant_id.clone(),
            workspace_id: workspace_id(),
            project_id: plan.contract.scope.project_id().cloned(),
            actor: "test".to_owned(),
            action: AuthorizationAction::Paid,
            origin: ApprovalOrigin::TrustedLocalUserUi,
            plan_id: Some(plan.plan_id.clone()),
            plan_hash: Some(plan.canonical_plan_hash.clone()),
            agent_run_id: None,
            data_classes: Default::default(),
            destinations: plan.contract.approved_data_destinations.clone(),
            cost_upper_bound: plan.contract.cost_upper_bound,
            resource_limits: Some(plan.contract.resource_limits.clone()),
            issued_at_ms: 2_000,
            expires_at_ms: Some(3_000_000),
            policy_epoch: 1,
            remaining_uses: 1,
        },
    )?;
    Ok(grant_id)
}

fn terminal_node(plan: &PlanEnvelope) -> &autov_contracts::plan::GraphNode {
    plan.contract
        .graph
        .nodes
        .iter()
        .find(|node| {
            !plan
                .contract
                .graph
                .edges
                .iter()
                .any(|edge| edge.from == node.node_id)
        })
        .expect("production plan has a terminal node")
}

fn seed_terminal_job(
    uow: &mut SqliteUnitOfWork,
    plan: &PlanEnvelope,
    key: &str,
    succeeded: bool,
    grant_ids: &[GrantId],
) -> Result<JobId, Box<dyn std::error::Error>> {
    let started = start_production(uow, &plan.plan_id, "test", key, grant_ids, 2_000)?;
    let job_id = started.job.job_id.clone();
    let mut job = started.job;
    if succeeded {
        let node = terminal_node(plan);
        let artifact_id = ArtifactId::new(format!("artifact-{key}"))?;
        let content = format!("artifact-{key}");
        let content_hash = ContentHash::from_bytes(content.as_bytes());
        within_transaction(uow, |repositories| {
            repositories.content().insert_artifact(&Artifact {
                artifact_id: artifact_id.clone(),
                content_hash: content_hash.clone(),
                media_type: node.output_contract.media_type.clone(),
                byte_len: u64::try_from(content.len()).unwrap_or(0),
                kind: node.output_contract.artifact_kind,
                created_at_ms: 2_001,
            })?;
            repositories.jobs().insert_attempt(&JobNodeAttempt {
                job_id: job_id.clone(),
                plan_node_id: node.node_id.clone(),
                attempt_no: 1,
                state: AttemptState::Succeeded,
                lease_epoch: 1,
                lease_ref: None,
                checkpoint_ref: None,
                result_refs: vec![ArtifactRef::new(artifact_id, content_hash)],
                error: None,
                started_at_ms: Some(2_000),
                ended_at_ms: Some(2_001),
            })
        })?;
    }
    let total = u32::try_from(plan.contract.graph.nodes.len()).unwrap_or(u32::MAX);
    job.progress.completed_nodes = if succeeded { total } else { 0 };
    job.progress.total_nodes = total;
    job.progress.indeterminate = false;
    job.state = if succeeded {
        JobState::Succeeded
    } else {
        JobState::Failed
    };
    job.terminal_reason = Some(if succeeded {
        "fixture success".to_owned()
    } else {
        "fixture failure".to_owned()
    });
    job.updated_at_ms = 2_002;
    let expected_version = job.aggregate_version;
    job.aggregate_version = job.aggregate_version.saturating_add(1);
    within_transaction(uow, |repositories| {
        repositories.jobs().update_job_cas(&job, expected_version)
    })?;
    Ok(job_id)
}

fn materialize_artifact_blob(dir: &TestDir, key: &str) -> Result<(), Box<dyn std::error::Error>> {
    let source = dir.path.join(format!("seed-{key}.bin"));
    fs::write(&source, format!("artifact-{key}").as_bytes())?;
    let mut blobs = FileBlobStore::open(dir.path.join(".autov"))?;
    blobs.put_file(&source)?;
    Ok(())
}

fn accept_report(
    uow: &mut SqliteUnitOfWork,
    job_id: &JobId,
    now_ms: i64,
) -> Result<autov_contracts::delivery::AcceptanceReport, Box<dyn std::error::Error>> {
    create_acceptance_report(uow, job_id, now_ms)?;
    Ok(record_acceptance_review(
        uow,
        job_id,
        ReviewDecision::Accept,
        "reviewer",
        None,
        now_ms + 1,
    )?)
}

#[test]
fn job_success_is_ready_for_review_until_trusted_acceptance(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("acceptance-review")?;
    let project_id = ProjectId::new("acceptance-project")?;
    let job_id;
    let revision_id;
    {
        let mut uow = SqliteUnitOfWork::open(dir.database())?;
        create_scene_project(&mut uow, &project_id)?;
        revision_id = get_project(&mut uow, &project_id)?
            .expect("project")
            .head_revision_id;
        let plan = compile_plan(&mut uow, &project_id, &dir)?;
        job_id = seed_terminal_job(&mut uow, &plan, "review", true, &[])?;
    }
    let executable = std::env::current_exe()?;
    let service = HostService::new(dir.path.clone(), workspace_id(), 1, providers())
        .with_trusted_approver(Some(executable.clone()));
    let report = match service.handle(HostRequest::CreateAcceptanceReport(
        CreateAcceptanceReportRequest {
            job_id: job_id.clone(),
        },
    )) {
        HostResponse::AcceptanceReport(Some(report)) => report,
        other => panic!("unexpected acceptance response: {other:?}"),
    };
    assert_eq!(report.technical_status, TechnicalStatus::Passed);
    assert_eq!(report.policy_status, PolicyStatus::NotRequired);
    assert_eq!(report.review_status, ReviewStatus::Pending);
    assert_eq!(report.delivery_status, DeliveryStatus::ReadyForReview);
    assert_eq!(report.revision_id, Some(revision_id));
    assert!(report.goal.is_some());
    assert!(report
        .required_outputs
        .iter()
        .all(|output| output.satisfied && !output.artifacts.is_empty()));
    assert!(report.evidence_refs.contains(&report.plan_hash));

    let denied = service.handle(HostRequest::RecordAcceptanceReview(
        RecordAcceptanceReviewRequest {
            job_id: job_id.clone(),
            decision: ReviewDecision::Accept,
            actor: "agent".to_owned(),
            note: None,
        },
    ));
    assert!(matches!(
        denied,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    let accepted = service.handle_for_client(
        HostRequest::RecordAcceptanceReview(RecordAcceptanceReviewRequest {
            job_id: job_id.clone(),
            decision: ReviewDecision::Accept,
            actor: "reviewer".to_owned(),
            note: Some("checked".to_owned()),
        }),
        Some(executable.as_path()),
    );
    let accepted = match accepted {
        HostResponse::AcceptanceReport(Some(report)) => report,
        other => panic!("unexpected acceptance response: {other:?}"),
    };
    assert_eq!(accepted.review_status, ReviewStatus::Accepted);
    assert_eq!(accepted.delivery_status, DeliveryStatus::Accepted);
    assert!(accepted.review.is_some());
    let fetched = service.handle(HostRequest::GetAcceptanceReport { job_id });
    assert!(matches!(
        fetched,
        HostResponse::AcceptanceReport(Some(report))
            if report.delivery_status == DeliveryStatus::Accepted
    ));
    Ok(())
}

#[test]
fn new_revision_does_not_inherit_a_previous_acceptance_report(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("acceptance-revision")?;
    let project_id = ProjectId::new("acceptance-revision-project")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    create_scene_project(&mut uow, &project_id)?;
    let plan_a = compile_plan(&mut uow, &project_id, &dir)?;
    let job_a = seed_terminal_job(&mut uow, &plan_a, "rev-a", true, &[])?;
    let _ = create_acceptance_report(&mut uow, &job_a, 2_100)?;
    let report_a = record_acceptance_review(
        &mut uow,
        &job_a,
        ReviewDecision::Accept,
        "reviewer",
        None,
        2_101,
    )?;
    assert_eq!(report_a.delivery_status, DeliveryStatus::Accepted);

    let project = get_project(&mut uow, &project_id)?.expect("project");
    apply_commands(
        &mut uow,
        &ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id: project.head_revision_id.clone(),
            idempotency_key: "acceptance-rev-b".to_owned(),
            commands: vec![CompositionCommand::SetLayerText {
                scene_id: autov_contracts::ids::SceneId::new("scene-1")?,
                layer_id: autov_contracts::ids::LayerId::new("text-1")?,
                text: "Revised".to_owned(),
            }],
            actor: "test".to_owned(),
        },
        2_200,
    )?;
    let plan_b = compile_plan(&mut uow, &project_id, &dir)?;
    let job_b = seed_terminal_job(&mut uow, &plan_b, "rev-b", true, &[])?;
    let report_b = create_acceptance_report(&mut uow, &job_b, 2_300)?;
    assert_ne!(report_a.acceptance_id, report_b.acceptance_id);
    assert_ne!(report_a.revision_id, report_b.revision_id);
    assert_eq!(report_b.review_status, ReviewStatus::Pending);
    assert_eq!(report_b.delivery_status, DeliveryStatus::ReadyForReview);
    let stored_a = get_acceptance_report(&mut uow, &job_a)?.expect("report a");
    assert_eq!(stored_a.delivery_status, DeliveryStatus::Accepted);
    assert_eq!(stored_a.revision_id, report_a.revision_id);
    Ok(())
}

#[test]
fn failed_technical_report_cannot_be_accepted() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("acceptance-failed")?;
    let project_id = ProjectId::new("acceptance-failed-project")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    create_scene_project(&mut uow, &project_id)?;
    let plan = compile_plan(&mut uow, &project_id, &dir)?;
    let job_id = seed_terminal_job(&mut uow, &plan, "failed", false, &[])?;
    let report = create_acceptance_report(&mut uow, &job_id, 2_100)?;
    assert_eq!(report.technical_status, TechnicalStatus::Failed);
    assert_eq!(report.delivery_status, DeliveryStatus::Blocked);
    assert!(!report.warnings.is_empty());
    let error = record_acceptance_review(
        &mut uow,
        &job_id,
        ReviewDecision::Accept,
        "reviewer",
        None,
        2_101,
    )
    .expect_err("a failed technical report cannot be accepted");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    let rejected = record_acceptance_review(
        &mut uow,
        &job_id,
        ReviewDecision::Reject,
        "reviewer",
        Some("output missing"),
        2_102,
    )?;
    assert_eq!(rejected.review_status, ReviewStatus::Rejected);
    assert_eq!(rejected.delivery_status, DeliveryStatus::Blocked);
    Ok(())
}

#[test]
fn paid_production_report_records_policy_satisfaction() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("acceptance-paid")?;
    let project_id = ProjectId::new("acceptance-paid-project")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    create_scene_project(&mut uow, &project_id)?;
    let plan = compile_paid_plan(&mut uow, &project_id)?;
    let grant_id = issue_paid_grant(&mut uow, &plan)?;
    let job_id = seed_terminal_job(&mut uow, &plan, "paid", true, &[grant_id])?;
    let report = create_acceptance_report(&mut uow, &job_id, 2_100)?;
    assert_eq!(report.technical_status, TechnicalStatus::Passed);
    assert_eq!(report.policy_status, PolicyStatus::Satisfied);
    assert_eq!(report.delivery_status, DeliveryStatus::ReadyForReview);
    Ok(())
}

#[test]
fn trusted_export_copies_accepted_artifact_and_records_receipt(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("export-accepted")?;
    let project_id = ProjectId::new("export-project")?;
    let job_id;
    let artifact_id;
    {
        let mut uow = SqliteUnitOfWork::open(dir.database())?;
        create_scene_project(&mut uow, &project_id)?;
        let plan = compile_plan(&mut uow, &project_id, &dir)?;
        job_id = seed_terminal_job(&mut uow, &plan, "export", true, &[])?;
        materialize_artifact_blob(&dir, "export")?;
        let report = accept_report(&mut uow, &job_id, 2_100)?;
        artifact_id = report.required_outputs[0].artifacts[0].artifact_id.clone();
    }
    let target = dir.path.join("exported.mp4");
    let request = ExportArtifactRequest {
        job_id: job_id.clone(),
        artifact_id,
        target_path: target.to_string_lossy().into_owned(),
        overwrite: false,
        actor: "exporter".to_owned(),
    };
    let executable = std::env::current_exe()?;
    let service = HostService::new(dir.path.clone(), workspace_id(), 1, providers())
        .with_trusted_approver(Some(executable.clone()));
    let denied = service.handle(HostRequest::ExportArtifact(request.clone()));
    assert!(matches!(
        denied,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    let receipt = match service.handle_for_client(
        HostRequest::ExportArtifact(request),
        Some(executable.as_path()),
    ) {
        HostResponse::ExportReceipt(receipt) => receipt,
        other => panic!("unexpected export response: {other:?}"),
    };
    assert_eq!(fs::read(&target)?, b"artifact-export");
    assert_eq!(receipt.byte_len, 15);
    assert_eq!(
        receipt.content_hash,
        ContentHash::from_bytes(b"artifact-export")
    );
    assert!(!receipt.overwritten);
    assert!(!receipt.target_redacted.is_empty());
    let receipts = match service.handle(HostRequest::ListExportReceipts {
        job_id: job_id.clone(),
    }) {
        HostResponse::ExportReceipts(receipts) => receipts,
        other => panic!("unexpected export list response: {other:?}"),
    };
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0].receipt_id, receipt.receipt_id);
    let blobs = FileBlobStore::open(dir.path.join(".autov"))?;
    assert_eq!(blobs.list_blobs()?.len(), 1);
    Ok(())
}

#[test]
fn export_overwrite_requires_trusted_confirmation_and_preserves_on_denial(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("export-overwrite")?;
    let project_id = ProjectId::new("export-overwrite-project")?;
    let target = dir.path.join("existing.mp4");
    fs::write(&target, b"old bytes")?;
    let job_id;
    let artifact_id;
    {
        let mut uow = SqliteUnitOfWork::open(dir.database())?;
        create_scene_project(&mut uow, &project_id)?;
        let plan = compile_plan(&mut uow, &project_id, &dir)?;
        job_id = seed_terminal_job(&mut uow, &plan, "overwrite", true, &[])?;
        materialize_artifact_blob(&dir, "overwrite")?;
        let report = accept_report(&mut uow, &job_id, 2_100)?;
        artifact_id = report.required_outputs[0].artifacts[0].artifact_id.clone();
    }
    let executable = std::env::current_exe()?;
    let service = HostService::new(dir.path.clone(), workspace_id(), 1, providers())
        .with_trusted_approver(Some(executable.clone()));
    let without_overwrite = ExportArtifactRequest {
        job_id: job_id.clone(),
        artifact_id: artifact_id.clone(),
        target_path: target.to_string_lossy().into_owned(),
        overwrite: false,
        actor: "exporter".to_owned(),
    };
    let denied = service.handle_for_client(
        HostRequest::ExportArtifact(without_overwrite),
        Some(executable.as_path()),
    );
    assert!(matches!(
        denied,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    assert_eq!(fs::read(&target)?, b"old bytes");
    let trusted_only = ExportArtifactRequest {
        overwrite: true,
        ..ExportArtifactRequest {
            job_id,
            artifact_id,
            target_path: target.to_string_lossy().into_owned(),
            overwrite: false,
            actor: "exporter".to_owned(),
        }
    };
    let denied = service.handle(HostRequest::ExportArtifact(trusted_only.clone()));
    assert!(matches!(
        denied,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    assert_eq!(fs::read(&target)?, b"old bytes");
    let receipt = match service.handle_for_client(
        HostRequest::ExportArtifact(trusted_only),
        Some(executable.as_path()),
    ) {
        HostResponse::ExportReceipt(receipt) => receipt,
        other => panic!("unexpected export response: {other:?}"),
    };
    assert!(receipt.overwritten);
    assert_eq!(fs::read(&target)?, b"artifact-overwrite");
    Ok(())
}

#[test]
fn failed_export_does_not_replace_an_existing_target() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("export-failure")?;
    let project_id = ProjectId::new("export-failure-project")?;
    let target = dir.path.join("existing.mp4");
    fs::write(&target, b"keep me")?;
    let job_id;
    let artifact_id;
    {
        let mut uow = SqliteUnitOfWork::open(dir.database())?;
        create_scene_project(&mut uow, &project_id)?;
        let plan = compile_plan(&mut uow, &project_id, &dir)?;
        job_id = seed_terminal_job(&mut uow, &plan, "missing-blob", true, &[])?;
        let report = accept_report(&mut uow, &job_id, 2_100)?;
        artifact_id = report.required_outputs[0].artifacts[0].artifact_id.clone();
    }
    let executable = std::env::current_exe()?;
    let service = HostService::new(dir.path.clone(), workspace_id(), 1, providers())
        .with_trusted_approver(Some(executable.clone()));
    let response = service.handle_for_client(
        HostRequest::ExportArtifact(ExportArtifactRequest {
            job_id,
            artifact_id,
            target_path: target.to_string_lossy().into_owned(),
            overwrite: true,
            actor: "exporter".to_owned(),
        }),
        Some(executable.as_path()),
    );
    assert!(matches!(response, HostResponse::Error(_)));
    assert_eq!(fs::read(&target)?, b"keep me");
    Ok(())
}

#[test]
fn export_receipt_target_redaction_removes_home_prefix() {
    let home = PathBuf::from("home").join("alice");
    let target = home.join("out.mp4");
    let redacted = autov_app::export::redact_path_with_home(&target, Some(&home));
    assert!(redacted.starts_with('~'));
    assert!(!redacted.contains("alice"));
}

#[test]
fn media_op_terminal_job_receives_technical_acceptance_without_production_scope(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("acceptance-media-op")?;
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let request = MediaOpRequest::Cut {
        request: MediaCutRequest {
            source: FileSource {
                path: dir.path.join("source.mp4").to_string_lossy().into_owned(),
                content_hash: ContentHash::from_bytes(b"media-op-source"),
                byte_len: 6,
            },
            output_path: dir.path.join("cut.mp4").to_string_lossy().into_owned(),
            interval: TimeInterval::new(
                RationalTime::from_millis(1_000)?,
                RationalTime::from_millis(2_000)?,
            )?,
            fps: Fps::new(30, 1)?,
            video_codec: "libopenh264".to_owned(),
            mode: MediaCutMode::ReencodeExact,
            preserve_audio: true,
        },
    };
    let plan = create_media_op_plan(&mut uow, &workspace_id(), &request)?;
    let started = start_job(
        &mut uow,
        &plan.plan_id,
        "test",
        "media-op-acceptance-job",
        &[],
        2_000,
    )?;
    let job_id = started.job.job_id.clone();
    let mut job = started.job;
    let node = terminal_node(&plan);
    let artifact_id = ArtifactId::new("artifact-media-op-acceptance")?;
    let content = b"artifact-media-op-acceptance";
    let content_hash = ContentHash::from_bytes(content);
    within_transaction(&mut uow, |repositories| {
        repositories.content().insert_artifact(&Artifact {
            artifact_id: artifact_id.clone(),
            content_hash: content_hash.clone(),
            media_type: node.output_contract.media_type.clone(),
            byte_len: u64::try_from(content.len()).unwrap_or(0),
            kind: node.output_contract.artifact_kind,
            created_at_ms: 2_001,
        })?;
        repositories.jobs().insert_attempt(&JobNodeAttempt {
            job_id: job_id.clone(),
            plan_node_id: node.node_id.clone(),
            attempt_no: 1,
            state: AttemptState::Succeeded,
            lease_epoch: 1,
            lease_ref: None,
            checkpoint_ref: None,
            result_refs: vec![ArtifactRef::new(artifact_id, content_hash.clone())],
            error: None,
            started_at_ms: Some(2_000),
            ended_at_ms: Some(2_001),
        })
    })?;
    job.progress.completed_nodes = 1;
    job.progress.total_nodes = 1;
    job.progress.indeterminate = false;
    job.state = JobState::Succeeded;
    job.terminal_reason = Some("fixture media-op success".to_owned());
    job.updated_at_ms = 2_002;
    let expected_version = job.aggregate_version;
    job.aggregate_version = job.aggregate_version.saturating_add(1);
    within_transaction(&mut uow, |repositories| {
        repositories.jobs().update_job_cas(&job, expected_version)
    })?;

    let report = create_acceptance_report(&mut uow, &job_id, 2_100)?;
    assert_eq!(report.technical_status, TechnicalStatus::Passed);
    assert_eq!(report.policy_status, PolicyStatus::NotRequired);
    assert_eq!(report.review_status, ReviewStatus::Pending);
    assert_eq!(report.delivery_status, DeliveryStatus::ReadyForReview);
    assert_eq!(report.project_id, None);
    assert_eq!(report.revision_id, None);
    assert_eq!(report.goal, None);
    assert_eq!(report.required_outputs.len(), 1);
    assert!(report.required_outputs[0].satisfied);
    assert_eq!(report.required_outputs[0].media_type, "video/mp4");
    assert!(report
        .evidence_refs
        .iter()
        .any(|hash| hash.as_str() == content_hash.as_str()));
    Ok(())
}
