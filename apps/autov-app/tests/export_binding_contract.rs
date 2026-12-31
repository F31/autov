use autov_app::service::HostService;
use autov_contracts::api::{CreateProductionPlanRequest, HostRequest, HostResponse};
use autov_contracts::capability::{
    FontResource, MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult,
    RenderSpec, RenderedFrames,
};
use autov_contracts::composition::PlacementMode;
use autov_contracts::content::ContentHash;
use autov_contracts::draft::{DraftKind, DraftTarget, SaveDraftRequest};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::export_binding::{ConfirmExportRequest, PrepareExportRequest};
use autov_contracts::ids::{ProjectId, SceneId, WorkspaceId};
use autov_contracts::plan::PlanBody;
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, ProjectCreateResult,
    VideoGoalSpec,
};
use autov_contracts::time::{Fps, RationalTime};
use autov_core::transaction::within_transaction;
use autov_infra::SqliteUnitOfWork;
use std::path::PathBuf;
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
        _output_dir: &std::path::Path,
        _cancel: &CancelToken,
    ) -> CoreResult<RenderedFrames> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "export binding tests do not execute render nodes",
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
            "export binding tests do not execute media probe nodes",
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
            "export binding tests do not execute compose nodes",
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
        name: format!("Export project {id}"),
        goal: VideoGoalSpec::new(format!("Export project {id}")),
        initial_composition: None,
        actor: "test".to_owned(),
    })));
    match response {
        HostResponse::ProjectCreated(result) => Ok(result),
        other => panic!("project create failed: {other:?}"),
    }
}

fn add_scene(
    service: &HostService,
    project: &ProjectCreateResult,
    revision_id: &autov_contracts::ids::RevisionId,
    scene_id: &SceneId,
    key: &str,
) -> Result<autov_contracts::ids::RevisionId, Box<dyn std::error::Error>> {
    let response = service.handle(HostRequest::ApplyCommands(ApplyCommandsRequest {
        project_id: project.project.project_id.clone(),
        base_revision_id: revision_id.clone(),
        idempotency_key: key.to_owned(),
        commands: vec![
            CompositionCommand::AddScene {
                scene_id: scene_id.clone(),
                duration: RationalTime::new(1, 1, 1)?,
            },
            CompositionCommand::SetPrimaryPlacement {
                placement: PlacementMode::Sequential {
                    ordered_refs: vec![scene_id.clone()],
                    constraints: Vec::new(),
                },
            },
        ],
        actor: "test".to_owned(),
    }));
    match response {
        HostResponse::CommandsApplied(result) => Ok(result.revision_id),
        other => panic!("apply commands failed: {other:?}"),
    }
}

fn save_draft(
    service: &HostService,
    project_id: &ProjectId,
    base_revision_id: &autov_contracts::ids::RevisionId,
    expected_seq: u64,
    key: &str,
) -> HostResponse {
    service.handle(HostRequest::SaveDraft(SaveDraftRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "alice".to_owned(),
        kind: DraftKind::Script,
        target: DraftTarget::ProjectRoot,
        base_revision_id: base_revision_id.clone(),
        expected_seq,
        payload: serde_json::json!({"text": format!("draft at seq {expected_seq}")}),
        asset_refs: Vec::new(),
        request_key: key.to_owned(),
    }))
}

fn prepare(service: &HostService, project_id: &ProjectId) -> HostResponse {
    service.handle(HostRequest::PrepareExport(PrepareExportRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "alice".to_owned(),
    }))
}

fn confirm(
    service: &HostService,
    project_id: &ProjectId,
    revision_id: &autov_contracts::ids::RevisionId,
    expected_head_revision_id: &autov_contracts::ids::RevisionId,
    continue_with_drafts: bool,
) -> HostResponse {
    service.handle(HostRequest::ConfirmExport(ConfirmExportRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "alice".to_owned(),
        revision_id: revision_id.clone(),
        expected_head_revision_id: expected_head_revision_id.clone(),
        continue_with_drafts,
    }))
}

fn expect_error(response: HostResponse, code: ErrorCode) -> CoreError {
    match response {
        HostResponse::Error(error) => {
            assert_eq!(error.code, code, "unexpected error: {error:?}");
            error
        }
        other => panic!("expected error {code:?}, got {other:?}"),
    }
}

#[test]
fn export_prepare_and_confirm_bind_version_and_keep_drafts(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("export-binding")?;
    let service = service(&directory);
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let project = create_project(&service, "export-binding")?;
    let project_id = project.project.project_id.clone();
    let scene_id = SceneId::new("scene-1")?;
    let revision_r2 = add_scene(
        &service,
        &project,
        &project.initial_revision.revision_id,
        &scene_id,
        "scene-r2",
    )?;
    let prepared = match prepare(&service, &project_id) {
        HostResponse::ExportPrepared(prepared) => prepared,
        other => panic!("export prepare failed: {other:?}"),
    };
    assert_eq!(prepared.head_revision_id, revision_r2);
    assert_eq!(prepared.head_revision_number, 2);
    assert_eq!(prepared.scene_count, 1);
    assert_eq!(prepared.duration_ms, 1000);
    assert_eq!(prepared.draft_count, 0);
    assert!(!prepared.requires_draft_confirmation);
    assert!(!prepared.empty);
    let draft = match save_draft(&service, &project_id, &revision_r2, 0, "draft-1") {
        HostResponse::DraftSaved(receipt) => receipt,
        other => panic!("draft save failed: {other:?}"),
    };
    let prepared_with_draft = match prepare(&service, &project_id) {
        HostResponse::ExportPrepared(prepared) => prepared,
        other => panic!("export prepare failed: {other:?}"),
    };
    assert_eq!(prepared_with_draft.draft_count, 1);
    assert!(prepared_with_draft.requires_draft_confirmation);
    assert_eq!(prepared_with_draft.drafts[0].draft_id, draft.draft_id);
    assert!(!prepared_with_draft.drafts[0].stale);
    let error = expect_error(
        confirm(&service, &project_id, &revision_r2, &revision_r2, false),
        ErrorCode::ValidationFailed,
    );
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details["reason"].as_str()),
        Some("unadopted_drafts")
    );
    let bound = match confirm(&service, &project_id, &revision_r2, &revision_r2, true) {
        HostResponse::ExportBound(bound) => bound,
        other => panic!("export confirm failed: {other:?}"),
    };
    assert_eq!(bound.revision_id, revision_r2);
    assert_eq!(bound.revision_number, 2);
    assert_eq!(bound.head_revision_id, revision_r2);
    assert_eq!(bound.ignored_draft_ids, vec![draft.draft_id.clone()]);
    assert!(bound.drafts_acknowledged);
    assert!(matches!(
        service.handle(HostRequest::ListEditingDrafts {
            workspace_id: workspace_id(),
            project_id: project_id.clone(),
            actor_id: "alice".to_owned(),
        }),
        HostResponse::EditingDrafts(drafts) if drafts.len() == 1
    ));
    within_transaction(&mut uow, |repositories| {
        assert!(repositories
            .delivery()
            .list_acceptance_reports()?
            .is_empty());
        assert!(repositories
            .delivery()
            .list_all_export_receipts()?
            .is_empty());
        Ok(())
    })?;
    Ok(())
}

#[test]
fn export_head_change_requires_reselection_and_empty_project_is_blocked(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("export-stale-head")?;
    let service = service(&directory);
    let project = create_project(&service, "export-stale-head")?;
    let project_id = project.project.project_id.clone();
    let empty = match prepare(&service, &project_id) {
        HostResponse::ExportPrepared(prepared) => prepared,
        other => panic!("export prepare failed: {other:?}"),
    };
    assert!(empty.empty);
    assert_eq!(empty.scene_count, 0);
    let empty_error = expect_error(
        confirm(
            &service,
            &project_id,
            &project.initial_revision.revision_id,
            &project.initial_revision.revision_id,
            true,
        ),
        ErrorCode::ValidationFailed,
    );
    assert_eq!(
        empty_error
            .details
            .as_ref()
            .and_then(|details| details["reason"].as_str()),
        Some("empty_project")
    );
    let scene_id = SceneId::new("scene-1")?;
    let revision_r2 = add_scene(
        &service,
        &project,
        &project.initial_revision.revision_id,
        &scene_id,
        "scene-r2",
    )?;
    let revision_r3 = add_scene(
        &service,
        &project,
        &revision_r2,
        &SceneId::new("scene-2")?,
        "scene-r3",
    )?;
    let stale = expect_error(
        confirm(&service, &project_id, &revision_r2, &revision_r2, true),
        ErrorCode::RevisionConflict,
    );
    assert_eq!(
        stale
            .details
            .as_ref()
            .and_then(|details| details["reason"].as_str()),
        Some("export_head_changed")
    );
    let unseen = expect_error(
        confirm(&service, &project_id, &revision_r3, &revision_r2, true),
        ErrorCode::RevisionConflict,
    );
    assert_eq!(
        unseen
            .details
            .as_ref()
            .and_then(|details| details["reason"].as_str()),
        Some("export_head_changed")
    );
    let historical = match confirm(&service, &project_id, &revision_r2, &revision_r3, true) {
        HostResponse::ExportBound(bound) => bound,
        other => panic!("historical export confirm failed: {other:?}"),
    };
    assert_eq!(historical.revision_id, revision_r2);
    assert_eq!(historical.head_revision_id, revision_r3);
    let fresh = match confirm(&service, &project_id, &revision_r3, &revision_r3, true) {
        HostResponse::ExportBound(bound) => bound,
        other => panic!("current head confirm failed: {other:?}"),
    };
    assert_eq!(fresh.revision_id, revision_r3);
    Ok(())
}

#[test]
fn production_plan_identity_uses_fixed_revision_not_draft_content(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("export-plan-identity")?;
    let service = service(&directory);
    let project = create_project(&service, "export-plan-identity")?;
    let project_id = project.project.project_id.clone();
    let scene_id = SceneId::new("scene-1")?;
    let revision_r2 = add_scene(
        &service,
        &project,
        &project.initial_revision.revision_id,
        &scene_id,
        "scene-r2",
    )?;
    assert!(matches!(
        save_draft(&service, &project_id, &revision_r2, 0, "plan-draft-1"),
        HostResponse::DraftSaved(_)
    ));
    let compile = |service: &HostService| -> Result<autov_contracts::plan::PlanEnvelope, Box<dyn std::error::Error>> {
        match service.handle(HostRequest::CreateProductionPlan(CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(revision_r2.clone()),
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "unused.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        })) {
            HostResponse::Plan(plan) => Ok(plan),
            other => panic!("production plan failed: {other:?}"),
        }
    };
    let first_plan = compile(&service)?;
    assert!(matches!(
        &first_plan.contract.body,
        PlanBody::Production(production) if production.revision_id == revision_r2
    ));
    assert!(matches!(
        save_draft(&service, &project_id, &revision_r2, 1, "plan-draft-2"),
        HostResponse::DraftSaved(_)
    ));
    let second_plan = compile(&service)?;
    assert_eq!(
        first_plan.canonical_plan_hash,
        second_plan.canonical_plan_hash
    );
    assert_eq!(first_plan.plan_id, second_plan.plan_id);
    let revision_r3 = add_scene(
        &service,
        &project,
        &revision_r2,
        &SceneId::new("scene-2")?,
        "scene-r3",
    )?;
    assert_ne!(revision_r3, revision_r2);
    let bound = match confirm(&service, &project_id, &revision_r2, &revision_r3, true) {
        HostResponse::ExportBound(bound) => bound,
        other => panic!("historical export confirm failed: {other:?}"),
    };
    assert_eq!(bound.revision_id, revision_r2);
    assert_eq!(bound.head_revision_id, revision_r3);
    Ok(())
}

#[test]
fn v096_t08_v4_export_stays_bound_while_v5_head_and_draft_remain(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("v096-t08-export-binding")?;
    let service = service(&directory);
    let project = create_project(&service, "v096-t08")?;
    let project_id = project.project.project_id.clone();
    let revision_r2 = add_scene(
        &service,
        &project,
        &project.initial_revision.revision_id,
        &SceneId::new("v096-t08-scene-1")?,
        "v096-t08-r2",
    )?;
    let revision_r3 = add_scene(
        &service,
        &project,
        &revision_r2,
        &SceneId::new("v096-t08-scene-2")?,
        "v096-t08-r3",
    )?;
    let revision_r4 = add_scene(
        &service,
        &project,
        &revision_r3,
        &SceneId::new("v096-t08-scene-3")?,
        "v096-t08-r4",
    )?;
    let revision_r5 = add_scene(
        &service,
        &project,
        &revision_r4,
        &SceneId::new("v096-t08-scene-4")?,
        "v096-t08-r5",
    )?;
    let draft = match save_draft(&service, &project_id, &revision_r5, 0, "v096-t08-draft") {
        HostResponse::DraftSaved(receipt) => receipt,
        other => panic!("save V096-T08 draft failed: {other:?}"),
    };
    let prepared = match prepare(&service, &project_id) {
        HostResponse::ExportPrepared(prepared) => prepared,
        other => panic!("prepare V096-T08 export failed: {other:?}"),
    };
    assert_eq!(prepared.head_revision_id, revision_r5);
    assert_eq!(prepared.head_revision_number, 5);
    assert_eq!(prepared.draft_count, 1);
    assert!(prepared.requires_draft_confirmation);
    let bound = match confirm(&service, &project_id, &revision_r4, &revision_r5, true) {
        HostResponse::ExportBound(bound) => bound,
        other => panic!("confirm V096-T08 historical export failed: {other:?}"),
    };
    assert_eq!(bound.revision_id, revision_r4);
    assert_eq!(bound.revision_number, 4);
    assert_eq!(bound.head_revision_id, revision_r5);
    assert!(bound.drafts_acknowledged);
    let after = match prepare(&service, &project_id) {
        HostResponse::ExportPrepared(prepared) => prepared,
        other => panic!("prepare after V096-T08 export failed: {other:?}"),
    };
    assert_eq!(after.head_revision_id, revision_r5);
    assert_eq!(after.head_revision_number, 5);
    assert_eq!(after.draft_count, 1);
    match service.handle(HostRequest::ListEditingDrafts {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "alice".to_owned(),
    }) {
        HostResponse::EditingDrafts(drafts) => {
            assert_eq!(drafts.len(), 1);
            assert_eq!(drafts[0].draft_id, draft.draft_id);
        }
        other => return Err(format!("list V096-T08 drafts failed: {other:?}").into()),
    }
    match service.handle(HostRequest::ListProjectAcceptanceReports {
        workspace_id: workspace_id(),
        project_id,
    }) {
        HostResponse::AcceptanceReports(reports) => assert!(
            reports.is_empty(),
            "export binding must not create or inherit acceptance reports"
        ),
        other => return Err(format!("list V096-T08 acceptance reports failed: {other:?}").into()),
    }
    Ok(())
}
