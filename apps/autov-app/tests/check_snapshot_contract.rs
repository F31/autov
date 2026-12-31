use autov_app::service::HostService;
use autov_contracts::api::{CreateProductionPlanRequest, HostRequest, HostResponse};
use autov_contracts::capability::{
    FontResource, MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult,
    RenderSpec, RenderedFrames,
};
use autov_contracts::checks::ListChecksRequest;
use autov_contracts::checks::RecheckRequest;
use autov_contracts::checks::{
    CheckCoverage, CheckIssueDisposition, CheckPhase, CheckScope, CheckSeverity, CheckTarget,
    RevalidateCheckIssueRequest,
};
use autov_contracts::composition::{ImageLayer, Layer, LayerContent, PlacementMode, Transform};
use autov_contracts::content::{
    ArtifactRef, Asset, AssetKind, AssetRef, ContentHash, Representation, RepresentationKind,
    RightsRecord, RightsStatus,
};
use autov_contracts::delivery::{
    AcceptanceReport, DeliveryStatus, PolicyStatus, RequiredOutput, ReviewStatus, TechnicalStatus,
};
use autov_contracts::draft::{DraftKind, DraftTarget, SaveDraftRequest};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{
    AcceptanceId, ArtifactId, AssetId, JobId, LayerId, NodeId, ProjectId, SceneId, WorkspaceId,
};
use autov_contracts::job::{Job, JobKind, JobProgress, JobState};
use autov_contracts::ports::{
    BlobStore, CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
    UnitOfWork,
};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, ProjectCreateResult,
    VideoGoalSpec,
};
use autov_contracts::time::{Fps, RationalTime};
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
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
            "check snapshot tests do not execute render nodes",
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
            "check snapshot tests do not execute media probe nodes",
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
            "check snapshot tests do not execute compose nodes",
        ))
    }
}

fn workspace_id() -> WorkspaceId {
    WorkspaceId::default_workspace().expect("workspace id")
}

fn service(directory: &TestDir) -> HostService {
    let providers = Arc::new(Providers {
        renderer: Arc::new(UnusedRenderer),
        media_probe: Arc::new(UnusedProbe),
        media_compose: Arc::new(UnusedComposer),
        media_ops: None,
        source_fetch: None,
        local_import: None,
    });
    HostService::new(directory.path.clone(), workspace_id(), 1, providers)
}

fn create_project(
    service: &HostService,
    id: &str,
) -> Result<ProjectCreateResult, Box<dyn std::error::Error>> {
    let response = service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
        workspace_id: workspace_id(),
        project_id: Some(ProjectId::new(id)?),
        name: format!("Check project {id}"),
        goal: VideoGoalSpec::new(format!("Check project {id}")),
        initial_composition: None,
        actor: "test".to_owned(),
    })));
    match response {
        HostResponse::ProjectCreated(result) => Ok(result),
        other => panic!("project create failed: {other:?}"),
    }
}

fn granted_rights() -> RightsRecord {
    RightsRecord {
        status: RightsStatus::Declared,
        access_right: RightsStatus::Declared,
        use_right: RightsStatus::Declared,
        ..RightsRecord::default()
    }
}

fn seed_asset(
    uow: &mut SqliteUnitOfWork,
    directory: &TestDir,
    asset_id: &str,
    bytes: &[u8],
) -> CoreResult<AssetRef> {
    let source = directory.path.join(format!("{asset_id}.bin"));
    std::fs::write(&source, bytes).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!("failed to write test asset source: {error}"),
        )
    })?;
    let mut blobs = FileBlobStore::open(directory.path.join(".autov"))?;
    let stored = blobs.put_file(&source)?;
    let asset = Asset {
        asset_id: AssetId::new(asset_id)?,
        content_hash: stored.content_hash.clone(),
        media_type: "image/png".to_owned(),
        byte_len: stored.byte_len,
        original_name: Some(format!("{asset_id}.png")),
        rights: granted_rights(),
        created_at_ms: 1,
        kind: AssetKind::MediaAsset,
    };
    uow.transaction(&mut |repositories| {
        repositories.content().insert_asset(&asset)?;
        repositories
            .content()
            .insert_representation(&Representation {
                representation_id: format!("{asset_id}-original"),
                asset_id: asset.asset_id.clone(),
                artifact_id: None,
                content_hash: asset.content_hash.clone(),
                purpose: "original".to_owned(),
                media_type: "image/png".to_owned(),
                created_at_ms: 2,
                representation_kind: RepresentationKind::Original,
            })
    })?;
    Ok(AssetRef {
        asset_id: asset.asset_id,
        content_hash: asset.content_hash,
    })
}

fn apply_commands(
    service: &HostService,
    project: &ProjectCreateResult,
    commands: Vec<CompositionCommand>,
    key: &str,
) -> Result<autov_contracts::project::CommandResult, Box<dyn std::error::Error>> {
    let response = service.handle(HostRequest::ApplyCommands(ApplyCommandsRequest {
        project_id: project.project.project_id.clone(),
        base_revision_id: project.initial_revision.revision_id.clone(),
        idempotency_key: key.to_owned(),
        commands,
        actor: "test".to_owned(),
    }));
    match response {
        HostResponse::CommandsApplied(result) => Ok(result),
        other => panic!("apply commands failed: {other:?}"),
    }
}

fn add_scene(scene_id: &SceneId) -> Vec<CompositionCommand> {
    vec![
        CompositionCommand::AddScene {
            scene_id: scene_id.clone(),
            duration: RationalTime::new(1, 1, 1).expect("duration"),
        },
        CompositionCommand::SetPrimaryPlacement {
            placement: PlacementMode::Sequential {
                ordered_refs: vec![scene_id.clone()],
                constraints: Vec::new(),
            },
        },
    ]
}

fn add_image(scene_id: &SceneId, asset: &AssetRef) -> Vec<CompositionCommand> {
    vec![
        CompositionCommand::AddScene {
            scene_id: scene_id.clone(),
            duration: RationalTime::new(1, 1, 1).expect("duration"),
        },
        CompositionCommand::AddLayer {
            scene_id: scene_id.clone(),
            layer: Layer {
                id: LayerId::new("image-1").expect("layer id"),
                parent: None,
                transform: Transform::default(),
                opacity: 1.0,
                content: LayerContent::Image(ImageLayer {
                    asset: asset.clone(),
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
    ]
}

fn list_checks(
    service: &HostService,
    project_id: &ProjectId,
    actor_id: &str,
    revision_id: Option<autov_contracts::ids::RevisionId>,
) -> HostResponse {
    service.handle(HostRequest::ListChecks(ListChecksRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: actor_id.to_owned(),
        revision_id,
        scopes: Vec::new(),
    }))
}

fn seed_acceptance_fixture(
    service: &HostService,
    uow: &mut SqliteUnitOfWork,
    label: &str,
    with_evidence: bool,
) -> Result<(ProjectId, AcceptanceReport), Box<dyn std::error::Error>> {
    let project = create_project(service, label)?;
    let project_id = project.project.project_id.clone();
    let scene_id = SceneId::new("scene-1")?;
    let applied = apply_commands(service, &project, add_scene(&scene_id), "add-scene")?;
    let plan = match service.handle(HostRequest::CreateProductionPlan(
        CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(applied.revision_id.clone()),
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "unused.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    )) {
        HostResponse::Plan(plan) => plan,
        other => panic!("production plan failed: {other:?}"),
    };
    let artifacts = if with_evidence {
        vec![ArtifactRef::new(
            ArtifactId::new("check-artifact")?,
            ContentHash::from_bytes(b"check-artifact"),
        )]
    } else {
        Vec::new()
    };
    let evidence_refs = if with_evidence {
        vec![plan.canonical_plan_hash.clone()]
    } else {
        Vec::new()
    };
    let report = AcceptanceReport {
        acceptance_id: AcceptanceId::new("check-acceptance")?,
        job_id: JobId::new("check-job")?,
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.canonical_plan_hash.clone(),
        project_id: Some(project_id.clone()),
        revision_id: Some(applied.revision_id.clone()),
        goal: None,
        required_outputs: vec![RequiredOutput {
            node_id: NodeId::new("check-output")?,
            media_type: "video/mp4".to_owned(),
            artifact_kind: autov_contracts::content::ArtifactKind::RenderedVideo,
            satisfied: true,
            artifacts,
        }],
        technical_status: TechnicalStatus::Passed,
        policy_status: PolicyStatus::NotRequired,
        review_status: ReviewStatus::Pending,
        delivery_status: DeliveryStatus::ReadyForReview,
        losses: Vec::new(),
        warnings: Vec::new(),
        evidence_refs,
        review: None,
        created_at_ms: 10,
        updated_at_ms: 10,
    };
    uow.transaction(&mut |repositories| {
        repositories.jobs().insert_job(&Job {
            job_id: report.job_id.clone(),
            plan_id: plan.plan_id.clone(),
            plan_hash: plan.canonical_plan_hash.clone(),
            kind: JobKind::Production,
            state: JobState::Succeeded,
            progress: JobProgress::default(),
            cancel_requested: false,
            aggregate_version: 1,
            created_at_ms: 10,
            updated_at_ms: 10,
            terminal_reason: Some("succeeded".to_owned()),
        })?;
        repositories.delivery().insert_acceptance_report(&report)
    })?;
    Ok((project_id, report))
}

fn save_draft(
    service: &HostService,
    project: &ProjectCreateResult,
    actor_id: &str,
    key: &str,
    asset_refs: Vec<AssetRef>,
) -> HostResponse {
    service.handle(HostRequest::SaveDraft(SaveDraftRequest {
        workspace_id: workspace_id(),
        project_id: project.project.project_id.clone(),
        actor_id: actor_id.to_owned(),
        kind: DraftKind::Script,
        target: DraftTarget::ProjectRoot,
        base_revision_id: project.initial_revision.revision_id.clone(),
        expected_seq: 0,
        payload: serde_json::json!({"text": "preflight"}),
        asset_refs,
        request_key: key.to_owned(),
    }))
}

#[test]
fn check_counts_and_issues_come_from_one_snapshot_and_drafts_are_separate(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("check-counts")?;
    let service = service(&directory);
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let project = create_project(&service, "check-counts")?;
    let project_id = project.project.project_id.clone();
    let asset = seed_asset(&mut uow, &directory, "check-asset", b"check-asset")?;
    let scene_id = SceneId::new("scene-1")?;
    let applied = apply_commands(
        &service,
        &project,
        add_image(&scene_id, &asset),
        "add-image",
    )?;
    let mut draft_project = project.clone();
    draft_project.initial_revision.revision_id = applied.revision_id;
    assert!(matches!(
        save_draft(
            &service,
            &draft_project,
            "alice",
            "alice-draft",
            vec![asset.clone()]
        ),
        HostResponse::DraftSaved(_)
    ));
    assert!(matches!(
        save_draft(&service, &draft_project, "bob", "bob-draft", Vec::new()),
        HostResponse::DraftSaved(_)
    ));
    assert!(matches!(
        service.handle(HostRequest::RevokeAssetAccess(
            autov_contracts::content_library::RevokeAssetAccessRequest {
                workspace_id: workspace_id(),
                asset_id: asset.asset_id.clone(),
                actor: "test".to_owned(),
            }
        )),
        HostResponse::AssetRevoked(_)
    ));
    let response = list_checks(&service, &project_id, "alice", None);
    let snapshot = match response {
        HostResponse::Checks(snapshot) => snapshot,
        other => panic!("list checks failed: {other:?}"),
    };
    assert_eq!(snapshot.rule_set_version, "v096-check-v1");
    assert!(!snapshot.stale);
    assert!(!snapshot.complete);
    assert!(!snapshot.passed);
    assert_eq!(snapshot.counts.total as usize, snapshot.issues.len());
    assert_eq!(
        snapshot.counts.error,
        snapshot
            .issues
            .iter()
            .filter(|issue| issue.severity == CheckSeverity::Error)
            .count() as u32
    );
    assert_eq!(snapshot.counts.blocking, snapshot.counts.error);
    assert!(snapshot.issues.iter().any(|issue| {
        issue.rule_id == "asset.revoked"
            && issue.rule_version == snapshot.rule_set_version
            && issue.phase == CheckPhase::PreProduction
            && issue.scope == CheckScope::Assets
            && issue.missing_evidence
            && issue.suggestion.is_some()
    }));
    let unique_ids = snapshot
        .issues
        .iter()
        .map(|issue| issue.issue_id.clone())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(unique_ids.len(), snapshot.issues.len());
    let composition = snapshot
        .scopes
        .iter()
        .find(|status| status.scope == CheckScope::Composition)
        .expect("composition scope");
    assert_eq!(composition.coverage, CheckCoverage::Executed);
    assert!(snapshot.scopes.iter().any(|status| {
        status.scope == CheckScope::Jobs && status.coverage == CheckCoverage::NotGenerated
    }));
    assert!(snapshot.scopes.iter().any(|status| {
        status.scope == CheckScope::Policy && status.coverage == CheckCoverage::NotApplicable
    }));
    assert_eq!(snapshot.draft_issues.len(), 1);
    assert_eq!(
        snapshot.draft_counts.total as usize,
        snapshot.draft_issues.len()
    );
    assert!(snapshot
        .draft_issues
        .iter()
        .all(|issue| issue.scope == CheckScope::Drafts));
    assert!(snapshot
        .draft_issues
        .iter()
        .any(|issue| issue.rule_id == "draft.asset_unavailable"));

    let bob = match list_checks(&service, &project_id, "bob", None) {
        HostResponse::Checks(snapshot) => snapshot,
        other => panic!("list checks failed: {other:?}"),
    };
    assert!(bob.draft_issues.is_empty());
    assert_eq!(bob.counts.total, snapshot.counts.total);
    Ok(())
}

#[test]
fn check_snapshot_marks_old_revision_stale_and_recheck_uses_current_head(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("check-stale")?;
    let service = service(&directory);
    let project = create_project(&service, "check-stale")?;
    let project_id = project.project.project_id.clone();
    let first_revision = project.initial_revision.revision_id.clone();
    let scene_id = SceneId::new("scene-1")?;
    let applied = apply_commands(&service, &project, add_scene(&scene_id), "add-scene")?;
    let old = match list_checks(&service, &project_id, "alice", Some(first_revision.clone())) {
        HostResponse::Checks(snapshot) => snapshot,
        other => panic!("list checks failed: {other:?}"),
    };
    assert!(old.stale);
    assert!(old.stale_reason.is_some());
    assert_eq!(old.revision_id, first_revision);
    assert_eq!(old.head_revision_id, applied.revision_id);
    assert!(!old.passed);
    assert!(old
        .scopes
        .iter()
        .any(|status| { status.coverage == CheckCoverage::Stale }));
    let fresh = service.handle(HostRequest::Recheck(RecheckRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "alice".to_owned(),
        revision_id: None,
        scopes: Vec::new(),
    }));
    let fresh = match fresh {
        HostResponse::Checks(snapshot) => snapshot,
        other => panic!("recheck failed: {other:?}"),
    };
    assert!(!fresh.stale);
    assert!(fresh.stale_reason.is_none());
    assert_eq!(fresh.revision_id, applied.revision_id);
    assert_eq!(fresh.rule_set_version, old.rule_set_version);
    assert!(fresh.scopes.iter().any(|status| {
        status.scope == CheckScope::Composition && status.coverage == CheckCoverage::Executed
    }));
    assert!(
        !fresh.passed,
        "missing jobs/delivery cannot be reported as passed"
    );
    Ok(())
}

#[test]
fn missing_delivery_evidence_blocks_check_pass() -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("check-delivery-evidence")?;
    let service = service(&directory);
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let (project_id, _report) =
        seed_acceptance_fixture(&service, &mut uow, "check-delivery", false)?;
    let deliveries = match service.handle(HostRequest::ListProjectAcceptanceReports {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
    }) {
        HostResponse::AcceptanceReports(reports) => reports,
        other => panic!("delivery list failed: {other:?}"),
    };
    assert_eq!(deliveries.len(), 1);
    assert_eq!(deliveries[0].acceptance_id.as_str(), "check-acceptance");
    let jobs = match service.handle(HostRequest::ListProjectJobs {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
    }) {
        HostResponse::Jobs(jobs) => jobs,
        other => panic!("job list failed: {other:?}"),
    };
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].job_id.as_str(), "check-job");
    let snapshot = match list_checks(&service, &project_id, "alice", None) {
        HostResponse::Checks(snapshot) => snapshot,
        other => panic!("list checks failed: {other:?}"),
    };
    let delivery_status = snapshot
        .scopes
        .iter()
        .find(|status| status.scope == CheckScope::Delivery)
        .expect("delivery scope");
    assert_eq!(delivery_status.coverage, CheckCoverage::Executed);
    assert_eq!(
        snapshot
            .issues
            .iter()
            .filter(|issue| issue.scope == CheckScope::Delivery)
            .count() as u32,
        delivery_status.issue_count
    );
    assert!(
        snapshot
            .issues
            .iter()
            .filter(|issue| {
                issue.scope == CheckScope::Delivery
                    && issue.severity == CheckSeverity::Error
                    && issue.missing_evidence
                    && matches!(
                        issue.target,
                        autov_contracts::checks::CheckTarget::Acceptance { .. }
                    )
            })
            .count()
            >= 2
    );
    assert!(snapshot
        .issues
        .iter()
        .any(|issue| issue.rule_id == "delivery.missing_evidence"));
    assert!(snapshot
        .issues
        .iter()
        .any(|issue| issue.rule_id == "delivery.output_missing"));
    assert!(!snapshot.passed);
    assert!(snapshot.counts.blocking >= 2);
    assert!(snapshot.issues.iter().any(|issue| {
        issue.rule_id == "delivery.review_pending"
            && issue.severity == CheckSeverity::Info
            && !issue.missing_evidence
    }));
    let policy = snapshot
        .scopes
        .iter()
        .find(|status| status.scope == CheckScope::Policy)
        .expect("policy scope");
    assert_eq!(policy.coverage, CheckCoverage::Executed);
    Ok(())
}

#[test]
fn revalidate_check_issue_uses_stable_target_and_actor_scope(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("check-revalidate")?;
    let service = service(&directory);
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let project = create_project(&service, "check-revalidate")?;
    let project_id = project.project.project_id.clone();
    let asset = seed_asset(&mut uow, &directory, "revalidate-asset", b"revalidate")?;
    let scene_id = SceneId::new("scene-1")?;
    let applied = apply_commands(
        &service,
        &project,
        add_image(&scene_id, &asset),
        "add-image",
    )?;
    let draft = service.handle(HostRequest::SaveDraft(SaveDraftRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "alice".to_owned(),
        kind: DraftKind::Script,
        target: DraftTarget::ProjectRoot,
        base_revision_id: applied.revision_id.clone(),
        expected_seq: 0,
        payload: serde_json::json!({"text": "draft"}),
        asset_refs: Vec::new(),
        request_key: "revalidate-draft-1".to_owned(),
    }));
    let draft_id = match draft {
        HostResponse::DraftSaved(receipt) => receipt.draft_id,
        other => panic!("draft save failed: {other:?}"),
    };
    let head = match service.handle(HostRequest::ApplyCommands(ApplyCommandsRequest {
        project_id: project_id.clone(),
        base_revision_id: applied.revision_id.clone(),
        idempotency_key: "advance-head".to_owned(),
        commands: add_scene(&SceneId::new("scene-2")?),
        actor: "test".to_owned(),
    })) {
        HostResponse::CommandsApplied(result) => result.revision_id,
        other => panic!("advance head failed: {other:?}"),
    };
    assert!(matches!(
        service.handle(HostRequest::RevokeAssetAccess(
            autov_contracts::content_library::RevokeAssetAccessRequest {
                workspace_id: workspace_id(),
                asset_id: asset.asset_id.clone(),
                actor: "test".to_owned(),
            }
        )),
        HostResponse::AssetRevoked(_)
    ));
    let snapshot = match list_checks(&service, &project_id, "alice", None) {
        HostResponse::Checks(snapshot) => snapshot,
        other => panic!("list checks failed: {other:?}"),
    };
    let asset_issue = snapshot
        .issues
        .iter()
        .find(|issue| issue.rule_id == "asset.revoked")
        .expect("revoked asset issue")
        .clone();
    let revalidate = |service: &HostService,
                      actor: &str,
                      revision: Option<autov_contracts::ids::RevisionId>,
                      issue_id: &str,
                      target: CheckTarget|
     -> HostResponse {
        service.handle(HostRequest::RevalidateCheckIssue(
            RevalidateCheckIssueRequest {
                workspace_id: workspace_id(),
                project_id: project_id.clone(),
                actor_id: actor.to_owned(),
                revision_id: revision,
                issue_id: issue_id.to_owned(),
                target,
            },
        ))
    };
    let present = match revalidate(
        &service,
        "alice",
        None,
        &asset_issue.issue_id,
        asset_issue.target.clone(),
    ) {
        HostResponse::CheckIssueRevalidated(result) => result,
        other => panic!("revalidate failed: {other:?}"),
    };
    assert_eq!(present.disposition, CheckIssueDisposition::Present);
    assert!(present.target_exists);
    assert!(!present.stale);
    assert_eq!(
        present.issue.as_ref().map(|issue| &issue.issue_id),
        Some(&asset_issue.issue_id)
    );
    let missing_target = CheckTarget::Scene {
        revision_id: applied.revision_id.clone(),
        scene_id: SceneId::new("missing-scene")?,
    };
    let missing = match revalidate(
        &service,
        "alice",
        None,
        &asset_issue.issue_id,
        missing_target,
    ) {
        HostResponse::CheckIssueRevalidated(result) => result,
        other => panic!("revalidate failed: {other:?}"),
    };
    assert_eq!(missing.disposition, CheckIssueDisposition::TargetMissing);
    assert!(!missing.target_exists);
    assert!(missing.issue.is_none());
    let stale_draft_snapshot = match list_checks(&service, &project_id, "alice", None) {
        HostResponse::Checks(snapshot) => snapshot,
        other => panic!("list checks failed: {other:?}"),
    };
    let stale_draft_issue = stale_draft_snapshot
        .draft_issues
        .iter()
        .find(|issue| issue.rule_id == "draft.base_stale")
        .expect("stale draft issue")
        .clone();
    let draft_target = CheckTarget::Draft {
        draft_id: draft_id.clone(),
    };
    let draft_present = match revalidate(
        &service,
        "alice",
        None,
        &stale_draft_issue.issue_id,
        draft_target.clone(),
    ) {
        HostResponse::CheckIssueRevalidated(result) => result,
        other => panic!("revalidate failed: {other:?}"),
    };
    assert_eq!(draft_present.disposition, CheckIssueDisposition::Present);
    let other_actor = match revalidate(
        &service,
        "bob",
        None,
        &stale_draft_issue.issue_id,
        draft_target.clone(),
    ) {
        HostResponse::CheckIssueRevalidated(result) => result,
        other => panic!("revalidate failed: {other:?}"),
    };
    assert_eq!(
        other_actor.disposition,
        CheckIssueDisposition::TargetMissing
    );
    assert!(other_actor.issue.is_none());
    assert!(matches!(
        service.handle(HostRequest::SaveDraft(SaveDraftRequest {
            workspace_id: workspace_id(),
            project_id: project_id.clone(),
            actor_id: "alice".to_owned(),
            kind: DraftKind::Script,
            target: DraftTarget::ProjectRoot,
            base_revision_id: head.clone(),
            expected_seq: 1,
            payload: serde_json::json!({"text": "draft updated"}),
            asset_refs: Vec::new(),
            request_key: "revalidate-draft-2".to_owned(),
        })),
        HostResponse::DraftSaved(_)
    ));
    let resolved = match revalidate(
        &service,
        "alice",
        None,
        &stale_draft_issue.issue_id,
        draft_target,
    ) {
        HostResponse::CheckIssueRevalidated(result) => result,
        other => panic!("revalidate failed: {other:?}"),
    };
    assert_eq!(resolved.disposition, CheckIssueDisposition::Resolved);
    assert!(resolved.target_exists);
    assert!(resolved.issue.is_none());
    let historical = match revalidate(
        &service,
        "alice",
        Some(applied.revision_id.clone()),
        &asset_issue.issue_id,
        asset_issue.target.clone(),
    ) {
        HostResponse::CheckIssueRevalidated(result) => result,
        other => panic!("revalidate failed: {other:?}"),
    };
    assert!(historical.stale);
    assert_eq!(historical.disposition, CheckIssueDisposition::Stale);
    assert!(historical.issue.is_some());
    Ok(())
}

#[test]
fn check_pass_does_not_auto_accept_and_keeps_review_pending(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("check-pass-review")?;
    let service = service(&directory);
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let (project_id, report) = seed_acceptance_fixture(&service, &mut uow, "check-pass", true)?;
    let snapshot = match list_checks(&service, &project_id, "alice", None) {
        HostResponse::Checks(snapshot) => snapshot,
        other => panic!("list checks failed: {other:?}"),
    };
    assert!(
        snapshot.complete,
        "all scopes should be Executed or NotApplicable; scopes={:?}",
        snapshot.scopes
    );
    assert_eq!(
        snapshot.counts.blocking, 0,
        "unexpected blocking issues: {:?}",
        snapshot.issues
    );
    assert!(snapshot.passed, "complete checks with evidence should pass");
    assert!(!snapshot.issues.iter().any(|issue| {
        issue.rule_id == "delivery.missing_evidence" || issue.rule_id == "delivery.output_missing"
    }));
    assert!(snapshot.issues.iter().any(|issue| {
        issue.rule_id == "delivery.review_pending"
            && issue.severity == CheckSeverity::Info
            && !issue.missing_evidence
    }));
    let reports = match service.handle(HostRequest::ListProjectAcceptanceReports {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
    }) {
        HostResponse::AcceptanceReports(reports) => reports,
        other => panic!("acceptance list failed: {other:?}"),
    };
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].acceptance_id, report.acceptance_id);
    assert_eq!(reports[0].review_status, ReviewStatus::Pending);
    assert!(reports[0].review.is_none());
    assert_eq!(reports[0].delivery_status, DeliveryStatus::ReadyForReview);
    Ok(())
}
