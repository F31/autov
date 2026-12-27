use autov_app::service::HostService;
use autov_contracts::api::{
    AddContentRetentionRootRequest, ArtifactViewRequest, CreateProbePlanRequest,
    ExecuteContentGcRequest, HostRequest, HostResponse, RemoveContentRetentionRootRequest,
};
use autov_contracts::capability::{
    MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult, RenderSpec,
    RenderedFrames,
};
use autov_contracts::composition::{ImageLayer, Layer, LayerContent, PlacementMode, Transform};
use autov_contracts::content::{
    Artifact, ArtifactKind, ArtifactRef, Asset, AssetKind, AssetRef, ContentGcExecution,
    ContentGcPreview, ContentHash, ContentRetentionRoot, Representation, RepresentationKind,
    RetentionRootKind, RetentionTarget, RightsRecord, StoredBlob,
};
use autov_contracts::delivery::{
    AcceptanceReport, DeliveryStatus, ExportReceipt, PolicyStatus, RequiredOutput, ReviewStatus,
    TechnicalStatus,
};
use autov_contracts::draft::{DraftKind, DraftTarget, SaveDraftRequest};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{
    AcceptanceId, ArtifactId, AssetId, ExportId, JobId, LayerId, NodeId, ProjectId, RevisionId,
    SceneId, WorkspaceId,
};
use autov_contracts::job::{AttemptState, Job, JobKind, JobNodeAttempt, JobProgress, JobState};
use autov_contracts::plan::PlanEnvelope;
use autov_contracts::ports::{
    BlobStore, CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, VideoGoalSpec,
};
use autov_contracts::proposal::{DismissProposalRequest, PreviewChangeRequest};
use autov_core::draft::save_draft;
use autov_core::project::apply_commands;
use autov_core::proposal::{dismiss_proposal, preview_change};
use autov_core::transaction::within_transaction;
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
use serde_json::json;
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
            "retention test does not execute render nodes",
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
            "retention test does not execute media probe nodes",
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
            "retention test does not execute compose nodes",
        ))
    }
}

struct SeededAsset {
    asset: Asset,
    proxy: Artifact,
    proxy_representation_id: String,
}

fn workspace_id() -> WorkspaceId {
    WorkspaceId::new("default").expect("workspace id")
}

fn trusted_path() -> PathBuf {
    std::env::current_exe().expect("test executable path")
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn service(workspace: &TestDir) -> HostService {
    let providers = Arc::new(Providers {
        renderer: Arc::new(UnusedRenderer),
        media_probe: Arc::new(UnusedProbe),
        media_compose: Arc::new(UnusedComposer),
        media_ops: None,
        source_fetch: None,
        local_import: None,
    });
    HostService::new(workspace.path.clone(), workspace_id(), 1, providers)
        .with_trusted_approver(Some(trusted_path()))
}

fn write_fixture(
    directory: &TestDir,
    name: &str,
    bytes: &[u8],
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let path = directory.path.join(name);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

fn seed_blob(
    directory: &TestDir,
    name: &str,
    bytes: &[u8],
) -> Result<StoredBlob, Box<dyn std::error::Error>> {
    let source = write_fixture(directory, name, bytes)?;
    let mut blobs = FileBlobStore::open(directory.path.join(".autov"))?;
    let committed = blobs.put_file(&source)?;
    Ok(StoredBlob {
        content_hash: committed.content_hash,
        byte_len: committed.byte_len,
    })
}

fn seed_artifact(
    directory: &TestDir,
    label: &str,
    artifact_id: &str,
    bytes: &[u8],
    now: i64,
) -> Result<Artifact, Box<dyn std::error::Error>> {
    let blob = seed_blob(directory, &format!("source-{label}.bin"), bytes)?;
    let artifact = Artifact {
        artifact_id: ArtifactId::new(artifact_id)?,
        content_hash: blob.content_hash,
        media_type: "application/octet-stream".to_owned(),
        byte_len: blob.byte_len,
        kind: ArtifactKind::Proxy,
        created_at_ms: now,
    };
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    within_transaction(&mut uow, |repositories| {
        repositories.content().insert_artifact(&artifact)
    })?;
    Ok(artifact)
}

fn seed_asset_with_proxy(
    directory: &TestDir,
    label: &str,
    now: i64,
) -> Result<SeededAsset, Box<dyn std::error::Error>> {
    let asset_id = AssetId::new(format!("asset-{label}"))?;
    let artifact_id = ArtifactId::new(format!("artifact-{label}-proxy"))?;
    let original = seed_blob(
        directory,
        &format!("source-{label}-original.bin"),
        format!("{label}-original").as_bytes(),
    )?;
    let proxy_blob = seed_blob(
        directory,
        &format!("source-{label}-proxy.bin"),
        format!("{label}-proxy").as_bytes(),
    )?;
    let asset = Asset {
        asset_id: asset_id.clone(),
        content_hash: original.content_hash.clone(),
        media_type: "application/octet-stream".to_owned(),
        byte_len: original.byte_len,
        original_name: Some(format!("{label}.bin")),
        rights: RightsRecord::default(),
        created_at_ms: now,
        kind: AssetKind::SourceAsset,
    };
    let proxy = Artifact {
        artifact_id: artifact_id.clone(),
        content_hash: proxy_blob.content_hash.clone(),
        media_type: "application/octet-stream".to_owned(),
        byte_len: proxy_blob.byte_len,
        kind: ArtifactKind::Proxy,
        created_at_ms: now,
    };
    let original_representation = Representation {
        representation_id: format!("{asset_id}-original"),
        asset_id: asset_id.clone(),
        artifact_id: None,
        content_hash: original.content_hash,
        purpose: "original".to_owned(),
        media_type: "application/octet-stream".to_owned(),
        created_at_ms: now,
        representation_kind: RepresentationKind::Original,
    };
    let proxy_representation_id = format!("{asset_id}-proxy");
    let proxy_representation = Representation {
        representation_id: proxy_representation_id.clone(),
        asset_id: asset_id.clone(),
        artifact_id: Some(artifact_id),
        content_hash: proxy_blob.content_hash,
        purpose: "proxy".to_owned(),
        media_type: "application/octet-stream".to_owned(),
        created_at_ms: now,
        representation_kind: RepresentationKind::Proxy,
    };
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    within_transaction(&mut uow, |repositories| {
        repositories.content().insert_asset(&asset)?;
        repositories.content().insert_artifact(&proxy)?;
        repositories
            .content()
            .insert_representation(&original_representation)?;
        repositories
            .content()
            .insert_representation(&proxy_representation)
    })?;
    Ok(SeededAsset {
        asset,
        proxy,
        proxy_representation_id,
    })
}

fn create_project_revision(
    service: &HostService,
) -> Result<RevisionId, Box<dyn std::error::Error>> {
    let response = service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
        workspace_id: workspace_id(),
        project_id: Some(ProjectId::new("project-gc").expect("project id")),
        name: "GC Project".to_owned(),
        goal: VideoGoalSpec::new("GC Project"),
        initial_composition: None,
        actor: "gc-test".to_owned(),
    })));
    match response {
        HostResponse::ProjectCreated(result) => Ok(result.initial_revision.revision_id),
        other => panic!("unexpected project creation response: {other:?}"),
    }
}

fn create_probe_plan(
    service: &HostService,
    source_path: &Path,
) -> Result<PlanEnvelope, Box<dyn std::error::Error>> {
    let response = service.handle(HostRequest::CreateProbePlan(CreateProbePlanRequest {
        source_path: source_path.to_string_lossy().into_owned(),
    }));
    match response {
        HostResponse::Plan(plan) => Ok(plan),
        other => panic!("unexpected probe plan response: {other:?}"),
    }
}

fn insert_active_job(
    directory: &TestDir,
    plan: &PlanEnvelope,
    result: ArtifactRef,
    now: i64,
) -> Result<(), Box<dyn std::error::Error>> {
    let job_id = JobId::new("gc-active-job")?;
    let job = Job {
        job_id: job_id.clone(),
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        kind: JobKind::Operation,
        state: JobState::Running,
        progress: JobProgress {
            completed_nodes: 0,
            total_nodes: 1,
            phase: None,
            indeterminate: false,
        },
        cancel_requested: false,
        aggregate_version: 1,
        created_at_ms: now,
        updated_at_ms: now,
        terminal_reason: None,
    };
    let attempt = JobNodeAttempt {
        job_id,
        plan_node_id: NodeId::new("probe-1")?,
        attempt_no: 1,
        state: AttemptState::Running,
        lease_epoch: 1,
        lease_ref: None,
        checkpoint_ref: None,
        result_refs: vec![result],
        error: None,
        started_at_ms: Some(now),
        ended_at_ms: None,
    };
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    within_transaction(&mut uow, |repositories| {
        repositories.jobs().insert_job(&job)?;
        repositories.jobs().insert_attempt(&attempt)
    })?;
    Ok(())
}

fn update_revision_adopted_artifacts(
    directory: &TestDir,
    revision_id: &RevisionId,
    artifact: ArtifactRef,
) -> Result<(), Box<dyn std::error::Error>> {
    let connection = rusqlite::Connection::open(directory.database())?;
    let adopted = serde_json::to_string(&vec![artifact])?;
    let updated = connection.execute(
        "UPDATE project_revisions SET adopted_artifacts_json = ?1 WHERE revision_id = ?2",
        rusqlite::params![adopted, revision_id.as_str()],
    )?;
    if updated != 1 {
        return Err("revision update did not affect one row".into());
    }
    Ok(())
}

fn add_root(
    service: &HostService,
    target: RetentionTarget,
    kind: RetentionRootKind,
    reason: &str,
) -> CoreResult<Vec<ContentRetentionRoot>> {
    match service.handle_for_client(
        HostRequest::AddContentRetentionRoot(AddContentRetentionRootRequest {
            target,
            kind,
            reason: reason.to_owned(),
            actor: "gc-test".to_owned(),
        }),
        Some(&trusted_path()),
    ) {
        HostResponse::ContentRetentionRoots(roots) => Ok(roots),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected retention root response: {other:?}"),
    }
}

fn remove_root(
    service: &HostService,
    target: RetentionTarget,
    kind: RetentionRootKind,
) -> CoreResult<Vec<ContentRetentionRoot>> {
    match service.handle_for_client(
        HostRequest::RemoveContentRetentionRoot(RemoveContentRetentionRootRequest { target, kind }),
        Some(&trusted_path()),
    ) {
        HostResponse::ContentRetentionRoots(roots) => Ok(roots),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected retention root removal response: {other:?}"),
    }
}

fn list_roots(service: &HostService) -> CoreResult<Vec<ContentRetentionRoot>> {
    match service.handle(HostRequest::ListContentRetentionRoots) {
        HostResponse::ContentRetentionRoots(roots) => Ok(roots),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected retention root list response: {other:?}"),
    }
}

fn preview_gc(service: &HostService) -> CoreResult<ContentGcPreview> {
    match service.handle(HostRequest::PreviewContentGc) {
        HostResponse::ContentGcPreview(preview) => Ok(preview),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected GC preview response: {other:?}"),
    }
}

fn execute_gc(service: &HostService, preview_hash: &ContentHash) -> CoreResult<ContentGcExecution> {
    match service.handle_for_client(
        HostRequest::ExecuteContentGc(ExecuteContentGcRequest {
            preview_hash: preview_hash.clone(),
        }),
        Some(&trusted_path()),
    ) {
        HostResponse::ContentGcExecuted(execution) => Ok(execution),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected GC execution response: {other:?}"),
    }
}

fn get_artifact(service: &HostService, artifact_id: &ArtifactId) -> CoreResult<Option<Artifact>> {
    match service.handle(HostRequest::GetArtifact(ArtifactViewRequest {
        artifact_id: artifact_id.clone(),
    })) {
        HostResponse::Artifact(view) => Ok(view.map(|view| view.artifact)),
        HostResponse::Error(error) => Err(error),
        other => panic!("unexpected artifact response: {other:?}"),
    }
}

#[test]
fn gc_root_set_protects_jobs_plans_revisions_locks_and_delivered_artifacts(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("gc-roots")?;
    let service = service(&directory);
    let now = now_ms();
    let revision_id = create_project_revision(&service)?;

    let active_job_artifact = seed_artifact(
        &directory,
        "active-job",
        "artifact-active-job",
        b"active-job-bytes",
        now,
    )?;
    let active_plan_source = write_fixture(
        &directory,
        "active-plan-source.bin",
        b"active-plan-source-bytes",
    )?;
    let active_plan = create_probe_plan(&service, &active_plan_source)?;
    insert_active_job(
        &directory,
        &active_plan,
        ArtifactRef::new(
            active_job_artifact.artifact_id.clone(),
            active_job_artifact.content_hash.clone(),
        ),
        now,
    )?;

    let plan_artifact = seed_artifact(
        &directory,
        "plan",
        "artifact-plan",
        b"plan-artifact-bytes",
        now,
    )?;
    let plan_blob_path = FileBlobStore::open(directory.path.join(".autov"))?
        .path_for(&plan_artifact.content_hash)?;
    let _unexpired_plan = create_probe_plan(&service, &plan_blob_path)?;

    let revision_artifact = seed_artifact(
        &directory,
        "revision",
        "artifact-revision",
        b"revision-artifact-bytes",
        now,
    )?;
    update_revision_adopted_artifacts(
        &directory,
        &revision_id,
        ArtifactRef::new(
            revision_artifact.artifact_id.clone(),
            revision_artifact.content_hash.clone(),
        ),
    )?;

    let locked = seed_asset_with_proxy(&directory, "locked", now)?;
    add_root(
        &service,
        RetentionTarget::Asset {
            asset_id: locked.asset.asset_id.clone(),
        },
        RetentionRootKind::UserLock,
        "user lock",
    )?;

    let delivered = seed_artifact(
        &directory,
        "delivered",
        "artifact-delivered",
        b"delivered-artifact-bytes",
        now,
    )?;
    let untrusted = service.handle(HostRequest::AddContentRetentionRoot(
        AddContentRetentionRootRequest {
            target: RetentionTarget::Artifact {
                artifact_id: delivered.artifact_id.clone(),
            },
            kind: RetentionRootKind::DeliveredArtifact,
            reason: "delivered".to_owned(),
            actor: "gc-test".to_owned(),
        },
    ));
    assert!(matches!(
        untrusted,
        HostResponse::Error(error) if error.code == ErrorCode::AuthorizationRequired
    ));
    add_root(
        &service,
        RetentionTarget::Artifact {
            artifact_id: delivered.artifact_id.clone(),
        },
        RetentionRootKind::DeliveredArtifact,
        "delivered",
    )?;

    let candidate = seed_asset_with_proxy(&directory, "candidate", now)?;
    assert_eq!(list_roots(&service)?.len(), 2);

    let preview = preview_gc(&service)?;
    assert_eq!(preview.candidate_artifacts.len(), 1);
    assert_eq!(
        preview.candidate_artifacts[0].artifact_id,
        candidate.proxy.artifact_id
    );
    assert_eq!(
        preview.candidate_representations,
        vec![candidate.proxy_representation_id.clone()]
    );
    assert_eq!(preview.candidate_blobs.len(), 1);
    assert_eq!(
        preview.candidate_blobs[0].content_hash,
        candidate.proxy.content_hash
    );
    for root in [
        &active_job_artifact.content_hash,
        &plan_artifact.content_hash,
        &revision_artifact.content_hash,
        &locked.proxy.content_hash,
        &delivered.content_hash,
        &candidate.asset.content_hash,
    ] {
        assert!(
            preview.root_hashes.contains(root),
            "GC preview is missing root {}",
            root.as_str()
        );
    }
    assert!(!preview.root_hashes.contains(&candidate.proxy.content_hash));
    Ok(())
}

#[test]
fn gc_execution_requires_a_current_preview_and_removes_only_candidates(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("gc-execute")?;
    let service = service(&directory);
    let now = now_ms();
    let candidate = seed_asset_with_proxy(&directory, "candidate", now)?;
    let rooted = seed_artifact(
        &directory,
        "rooted",
        "artifact-rooted",
        b"rooted-bytes",
        now,
    )?;
    add_root(
        &service,
        RetentionTarget::Artifact {
            artifact_id: rooted.artifact_id.clone(),
        },
        RetentionRootKind::DeliveredArtifact,
        "delivered root",
    )?;
    let orphan = seed_blob(&directory, "source-orphan.bin", b"orphan-bytes")?;

    let first_preview = preview_gc(&service)?;
    assert_eq!(first_preview.candidate_artifacts.len(), 1);
    assert_eq!(
        first_preview.candidate_artifacts[0].artifact_id,
        candidate.proxy.artifact_id
    );
    assert!(first_preview
        .candidate_blobs
        .iter()
        .any(|blob| blob.content_hash == candidate.proxy.content_hash));
    assert!(first_preview
        .candidate_blobs
        .iter()
        .any(|blob| blob.content_hash == orphan.content_hash));
    let stale_hash = first_preview.preview_hash.clone();

    add_root(
        &service,
        RetentionTarget::Artifact {
            artifact_id: candidate.proxy.artifact_id.clone(),
        },
        RetentionRootKind::DeliveredArtifact,
        "became delivered",
    )?;
    let stale =
        execute_gc(&service, &stale_hash).expect_err("an outdated preview must not execute");
    assert_eq!(stale.code, ErrorCode::ValidationFailed);
    assert!(get_artifact(&service, &candidate.proxy.artifact_id)?.is_some());
    assert!(
        FileBlobStore::open(directory.path.join(".autov"))?.exists(&candidate.proxy.content_hash)
    );

    remove_root(
        &service,
        RetentionTarget::Artifact {
            artifact_id: candidate.proxy.artifact_id.clone(),
        },
        RetentionRootKind::DeliveredArtifact,
    )?;
    let preview = preview_gc(&service)?;
    let execution = execute_gc(&service, &preview.preview_hash)?;
    assert_eq!(execution.artifacts_removed, 1);
    assert_eq!(execution.representations_removed, 1);
    assert_eq!(execution.blobs_removed, 2);
    assert_eq!(execution.blobs_already_absent, 0);
    assert!(execution.failed_blobs.is_empty());

    assert!(get_artifact(&service, &candidate.proxy.artifact_id)?.is_none());
    assert!(get_artifact(&service, &rooted.artifact_id)?.is_some());
    let blobs = FileBlobStore::open(directory.path.join(".autov"))?;
    assert!(!blobs.exists(&candidate.proxy.content_hash));
    assert!(blobs.exists(&rooted.content_hash));
    assert!(!blobs.exists(&orphan.content_hash));

    match service.handle(HostRequest::GetAsset {
        asset_id: candidate.asset.asset_id.clone(),
    }) {
        HostResponse::Asset(Some(detail)) => {
            assert_eq!(detail.representations.len(), 1);
            assert_eq!(
                detail.representations[0].representation_kind,
                RepresentationKind::Original
            );
        }
        other => panic!("unexpected asset response: {other:?}"),
    }
    let next_preview = preview_gc(&service)?;
    assert!(next_preview.candidate_artifacts.is_empty());
    assert!(next_preview.candidate_blobs.is_empty());
    Ok(())
}

#[test]
fn draft_and_pending_proposal_representations_are_gc_roots(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("gc-draft-proposal-roots")?;
    let service = service(&directory);
    let now = now_ms();
    let project_id = ProjectId::new("project-gc")?;
    let base_revision = create_project_revision(&service)?;
    let candidate = seed_asset_with_proxy(&directory, "draft-root", now)?;
    let candidate_ref = AssetRef {
        asset_id: candidate.asset.asset_id.clone(),
        content_hash: candidate.asset.content_hash.clone(),
    };
    let scene_id = SceneId::new("gc-scene")?;
    let layer_id = LayerId::new("gc-image")?;
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let applied = apply_commands(
        &mut uow,
        &ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id: base_revision,
            idempotency_key: "gc-scene".to_owned(),
            commands: vec![
                CompositionCommand::AddScene {
                    scene_id: scene_id.clone(),
                    duration: autov_contracts::time::RationalTime::new(1, 1, 1)?,
                },
                CompositionCommand::AddLayer {
                    scene_id: scene_id.clone(),
                    layer: Layer {
                        id: layer_id.clone(),
                        parent: None,
                        transform: Transform::default(),
                        opacity: 1.0,
                        content: LayerContent::Image(ImageLayer {
                            asset: candidate_ref.clone(),
                            width: 320.0,
                            height: 180.0,
                        }),

                        clip_rect: None,

                        overlay_role: None,

                        overlay_target: None,
                    },
                },
                CompositionCommand::SetPrimaryPlacement {
                    placement: PlacementMode::Sequential {
                        ordered_refs: vec![scene_id.clone()],
                        constraints: Vec::new(),
                    },
                },
            ],
            actor: "gc-test".to_owned(),
        },
        now + 1,
    )?;
    let draft = save_draft(
        &mut uow,
        &SaveDraftRequest {
            workspace_id: workspace_id(),
            project_id: project_id.clone(),
            actor_id: "gc-test".to_owned(),
            kind: DraftKind::Script,
            target: DraftTarget::Scene {
                scene_id: scene_id.clone(),
            },
            base_revision_id: applied.revision_id.clone(),
            expected_seq: 0,
            payload: json!({"text": "draft"}),
            asset_refs: vec![candidate_ref.clone()],
            request_key: "gc-draft".to_owned(),
        },
        now + 2,
    )?;
    let with_draft = preview_gc(&service)?;
    assert!(with_draft
        .root_hashes
        .contains(&candidate.proxy.content_hash));
    assert!(!with_draft
        .candidate_artifacts
        .iter()
        .any(|artifact| artifact.artifact_id == candidate.proxy.artifact_id));
    let removed = within_transaction(&mut uow, |repositories| {
        repositories
            .projects()
            .delete_editing_draft(&draft.draft_id, 1)
    })?;
    assert!(removed);
    let without_draft = preview_gc(&service)?;
    assert!(!without_draft
        .root_hashes
        .contains(&candidate.proxy.content_hash));
    assert!(without_draft
        .candidate_artifacts
        .iter()
        .any(|artifact| artifact.artifact_id == candidate.proxy.artifact_id));

    let proposal = preview_change(
        &mut uow,
        &PreviewChangeRequest {
            workspace_id: workspace_id(),
            project_id: project_id.clone(),
            actor_id: "gc-test".to_owned(),
            base_revision_id: applied.revision_id.clone(),
            targets: vec![DraftTarget::Scene {
                scene_id: scene_id.clone(),
            }],
            input_drafts: Vec::new(),
            commands: vec![CompositionCommand::SetLayerAsset {
                scene_id: scene_id.clone(),
                layer_id: layer_id.clone(),
                asset: candidate_ref.clone(),
            }],
        },
        now + 3,
    )?;
    let with_proposal = preview_gc(&service)?;
    assert!(with_proposal
        .root_hashes
        .contains(&candidate.proxy.content_hash));
    assert!(!with_proposal
        .candidate_artifacts
        .iter()
        .any(|artifact| artifact.artifact_id == candidate.proxy.artifact_id));
    dismiss_proposal(
        &mut uow,
        &DismissProposalRequest {
            workspace_id: workspace_id(),
            project_id,
            actor_id: "gc-test".to_owned(),
            proposal_id: proposal.proposal_id,
        },
        now + 4,
    )?;
    let after_dismiss = preview_gc(&service)?;
    assert!(!after_dismiss
        .root_hashes
        .contains(&candidate.proxy.content_hash));
    assert!(after_dismiss
        .candidate_artifacts
        .iter()
        .any(|artifact| artifact.artifact_id == candidate.proxy.artifact_id));
    Ok(())
}

#[test]
fn delivery_records_are_gc_roots() -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("gc-delivery-roots")?;
    let service = service(&directory);
    let now = now_ms();
    let source = write_fixture(&directory, "gc-delivery-plan.bin", b"gc-delivery-plan")?;
    let plan = create_probe_plan(&service, &source)?;
    let job_artifact = seed_artifact(&directory, "job", "artifact-gc-job", b"gc-job-bytes", now)?;
    insert_active_job(
        &directory,
        &plan,
        ArtifactRef::new(
            job_artifact.artifact_id.clone(),
            job_artifact.content_hash.clone(),
        ),
        now,
    )?;
    let acceptance_artifact = seed_artifact(
        &directory,
        "acceptance",
        "artifact-gc-acceptance",
        b"gc-acceptance-bytes",
        now,
    )?;
    let export_artifact = seed_artifact(
        &directory,
        "export",
        "artifact-gc-export",
        b"gc-export-bytes",
        now,
    )?;
    let before = preview_gc(&service)?;
    assert!(before
        .candidate_artifacts
        .iter()
        .any(|artifact| artifact.artifact_id == acceptance_artifact.artifact_id));
    assert!(before
        .candidate_artifacts
        .iter()
        .any(|artifact| artifact.artifact_id == export_artifact.artifact_id));

    let job_id = JobId::new("gc-active-job")?;
    let acceptance_id = AcceptanceId::new("gc-acceptance")?;
    let report = AcceptanceReport {
        acceptance_id: acceptance_id.clone(),
        job_id: job_id.clone(),
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        project_id: None,
        revision_id: None,
        goal: None,
        required_outputs: vec![RequiredOutput {
            node_id: NodeId::new("gc-delivery-output")?,
            media_type: "video/mp4".to_owned(),
            artifact_kind: ArtifactKind::RenderedVideo,
            satisfied: true,
            artifacts: vec![ArtifactRef::new(
                acceptance_artifact.artifact_id.clone(),
                acceptance_artifact.content_hash.clone(),
            )],
        }],
        technical_status: TechnicalStatus::Passed,
        policy_status: PolicyStatus::NotRequired,
        review_status: ReviewStatus::Pending,
        delivery_status: DeliveryStatus::ReadyForReview,
        losses: Vec::new(),
        warnings: Vec::new(),
        evidence_refs: Vec::new(),
        review: None,
        created_at_ms: now + 1,
        updated_at_ms: now + 1,
    };
    let receipt = ExportReceipt {
        receipt_id: ExportId::new("gc-export")?,
        job_id,
        acceptance_id,
        artifact_id: export_artifact.artifact_id.clone(),
        content_hash: export_artifact.content_hash.clone(),
        byte_len: export_artifact.byte_len,
        target_redacted: "~/gc-export.mp4".to_owned(),
        overwritten: false,
        actor: "gc-test".to_owned(),
        exported_at_ms: now + 2,
    };
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    within_transaction(&mut uow, |repositories| {
        repositories.delivery().insert_acceptance_report(&report)?;
        repositories.delivery().insert_export_receipt(&receipt)
    })?;
    let after = preview_gc(&service)?;
    assert!(after
        .root_hashes
        .contains(&acceptance_artifact.content_hash));
    assert!(after.root_hashes.contains(&export_artifact.content_hash));
    assert!(!after
        .candidate_artifacts
        .iter()
        .any(|artifact| artifact.artifact_id == acceptance_artifact.artifact_id));
    assert!(!after
        .candidate_artifacts
        .iter()
        .any(|artifact| artifact.artifact_id == export_artifact.artifact_id));
    Ok(())
}
