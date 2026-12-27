use autov_app::service::HostService;
use autov_contracts::api::{HostRequest, HostResponse, HOST_PROTOCOL_VERSION};
use autov_contracts::capability::{
    MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult, RenderSpec,
    RenderedFrames,
};
use autov_contracts::draft::{DraftKind, DraftTarget, SaveDraftRequest};
use autov_contracts::editor::{EditorSelection, EditorView, SaveResumePositionRequest};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{ProjectId, RevisionId, WorkspaceId};
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
};
use autov_contracts::project::{
    CompositionCommand, CreateProjectRequest, ForkProjectRequest, NameRevisionRequest,
    ProjectState, RenameProjectRequest, RestoreNamedVersionRequest, SetProjectStateRequest,
    VideoGoalSpec,
};
use autov_contracts::project_backup::{ProjectBackupRequest, RestoreProjectBackupRequest};
use autov_contracts::project_cards::{ListProjectsRequest, ResumeProjectRequest};
use autov_contracts::proposal::{AdoptProposalRequest, PreviewChangeRequest};
use autov_contracts::time::RationalTime;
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
            "R4 host tests do not execute render nodes",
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
            "R4 host tests do not execute media probe nodes",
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
            "R4 host tests do not execute compose nodes",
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

fn create_project(service: &HostService, id: &str, name: &str) -> HostResponse {
    service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
        workspace_id: workspace_id(),
        project_id: Some(ProjectId::new(id).expect("project id")),
        name: name.to_owned(),
        goal: VideoGoalSpec::new(name),
        initial_composition: None,
        actor: "test".to_owned(),
    })))
}

fn save_draft(
    service: &HostService,
    project_id: &ProjectId,
    base_revision_id: &RevisionId,
    actor: &str,
    request_key: &str,
) -> HostResponse {
    service.handle(HostRequest::SaveDraft(SaveDraftRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: actor.to_owned(),
        kind: DraftKind::Script,
        target: DraftTarget::ProjectRoot,
        base_revision_id: base_revision_id.clone(),
        expected_seq: 0,
        payload: serde_json::json!({"text": "draft"}),
        asset_refs: Vec::new(),
        request_key: request_key.to_owned(),
    }))
}

#[test]
fn project_cards_scope_private_editing_state_and_resume_selection(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("r4-project-cards")?;
    let service = service(&directory);
    let project_a = ProjectId::new("cards-a")?;
    let project_b = ProjectId::new("cards-b")?;
    let created_a = match create_project(&service, "cards-a", "Cards A") {
        HostResponse::ProjectCreated(result) => result,
        other => panic!("project create failed: {other:?}"),
    };
    assert!(matches!(
        create_project(&service, "cards-b", "Cards B"),
        HostResponse::ProjectCreated(_)
    ));
    let archived = service.handle(HostRequest::SetProjectState(SetProjectStateRequest {
        project_id: project_b.clone(),
        expected_metadata_version: 1,
        target_state: ProjectState::Archived,
        actor: "test".to_owned(),
    }));
    assert!(matches!(
        archived,
        HostResponse::Project(Some(project)) if project.state == ProjectState::Archived
    ));

    let first = save_draft(
        &service,
        &project_a,
        &created_a.project.head_revision_id,
        "alice",
        "alice-draft",
    );
    let receipt = match first {
        HostResponse::DraftSaved(receipt) => receipt,
        other => panic!("draft save failed: {other:?}"),
    };
    assert_eq!(receipt.draft_seq, 1);
    assert_eq!(receipt.actor_id, "alice");
    let retry = save_draft(
        &service,
        &project_a,
        &created_a.project.head_revision_id,
        "alice",
        "alice-draft",
    );
    assert_eq!(retry, HostResponse::DraftSaved(receipt.clone()));
    let listed_drafts = service.handle(HostRequest::ListEditingDrafts {
        workspace_id: workspace_id(),
        project_id: project_a.clone(),
        actor_id: "alice".to_owned(),
    });
    assert!(matches!(
        listed_drafts,
        HostResponse::EditingDrafts(drafts)
            if drafts.len() == 1 && drafts[0].draft_id == receipt.draft_id
    ));
    let stale = service.handle(HostRequest::SaveDraft(SaveDraftRequest {
        workspace_id: workspace_id(),
        project_id: project_a.clone(),
        actor_id: "alice".to_owned(),
        kind: DraftKind::Script,
        target: DraftTarget::ProjectRoot,
        base_revision_id: created_a.project.head_revision_id.clone(),
        expected_seq: 0,
        payload: serde_json::json!({"text": "stale"}),
        asset_refs: Vec::new(),
        request_key: "alice-stale".to_owned(),
    }));
    assert!(matches!(
        stale,
        HostResponse::Error(error) if error.code == ErrorCode::DraftConflict
    ));
    let bob = save_draft(
        &service,
        &project_a,
        &created_a.project.head_revision_id,
        "bob",
        "bob-draft",
    );
    assert!(matches!(bob, HostResponse::DraftSaved(_)));

    let position = service.handle(HostRequest::SaveResumePosition(SaveResumePositionRequest {
        workspace_id: workspace_id(),
        project_id: project_a.clone(),
        actor_id: "alice".to_owned(),
        revision_id: created_a.project.head_revision_id.clone(),
        view: EditorView::Storyboard,
        selection: EditorSelection::ProjectRoot,
        playhead: RationalTime::new(0, 1, 30)?,
    }));
    let saved_position = match position {
        HostResponse::ResumePosition(Some(position)) => position,
        other => panic!("resume position save failed: {other:?}"),
    };
    let loaded_position = service.handle(HostRequest::GetResumePosition {
        workspace_id: workspace_id(),
        project_id: project_a.clone(),
        actor_id: "alice".to_owned(),
    });
    assert_eq!(
        loaded_position,
        HostResponse::ResumePosition(Some(saved_position))
    );

    let cards = service.handle(HostRequest::ListProjects(ListProjectsRequest {
        workspace_id: workspace_id(),
        actor_id: "alice".to_owned(),
        states: Vec::new(),
        drafts_only: false,
    }));
    let cards = match cards {
        HostResponse::ProjectCards(cards) => cards,
        other => panic!("project card list failed: {other:?}"),
    };
    assert_eq!(cards.len(), 2);
    let card_a = cards
        .iter()
        .find(|card| card.project.project_id == project_a)
        .expect("project A card");
    assert!(card_a.writable);
    assert_eq!(
        card_a
            .draft_summary
            .as_ref()
            .map(|summary| summary.draft_count),
        Some(1)
    );
    assert_eq!(
        card_a
            .draft_summary
            .as_ref()
            .map(|summary| summary.latest_draft_id.clone()),
        Some(receipt.draft_id.clone())
    );
    assert_eq!(
        card_a
            .resume_position
            .as_ref()
            .map(|position| position.view),
        Some(EditorView::Storyboard)
    );
    let card_b = cards
        .iter()
        .find(|card| card.project.project_id == project_b)
        .expect("project B card");
    assert!(!card_b.writable);
    assert!(card_b.draft_summary.is_none());
    assert!(card_b.resume_position.is_none());

    let bob_cards = service.handle(HostRequest::ListProjects(ListProjectsRequest {
        workspace_id: workspace_id(),
        actor_id: "bob".to_owned(),
        states: Vec::new(),
        drafts_only: false,
    }));
    let bob_cards = match bob_cards {
        HostResponse::ProjectCards(cards) => cards,
        other => panic!("project card list failed: {other:?}"),
    };
    let bob_card_a = bob_cards
        .iter()
        .find(|card| card.project.project_id == project_a)
        .expect("project A card for bob");
    assert_eq!(
        bob_card_a
            .draft_summary
            .as_ref()
            .map(|summary| summary.actor_id.clone()),
        Some("bob".to_owned())
    );
    assert!(bob_card_a.resume_position.is_none());

    let archived_cards = service.handle(HostRequest::ListProjects(ListProjectsRequest {
        workspace_id: workspace_id(),
        actor_id: "alice".to_owned(),
        states: vec![ProjectState::Archived],
        drafts_only: false,
    }));
    assert!(matches!(
        archived_cards,
        HostResponse::ProjectCards(cards) if cards.len() == 1 && cards[0].project.project_id == project_b
    ));
    let draft_cards = service.handle(HostRequest::ListProjects(ListProjectsRequest {
        workspace_id: workspace_id(),
        actor_id: "alice".to_owned(),
        states: Vec::new(),
        drafts_only: true,
    }));
    assert!(matches!(
        draft_cards,
        HostResponse::ProjectCards(cards) if cards.len() == 1 && cards[0].project.project_id == project_a
    ));
    let resumed = service.handle(HostRequest::ResumeProject(ResumeProjectRequest {
        workspace_id: workspace_id(),
        project_id: project_a.clone(),
        actor_id: "alice".to_owned(),
    }));
    assert!(matches!(
        resumed,
        HostResponse::ProjectCard(Some(card))
            if card.project.project_id == project_a
                && card.draft_summary.as_ref().is_some_and(|summary| summary.draft_count == 1)
                && card.resume_position.is_some()
                && card.writable
    ));
    let resumed_archive = service.handle(HostRequest::ResumeProject(ResumeProjectRequest {
        workspace_id: workspace_id(),
        project_id: project_b.clone(),
        actor_id: "alice".to_owned(),
    }));
    assert!(matches!(
        resumed_archive,
        HostResponse::ProjectCard(Some(card)) if !card.writable
    ));
    let missing = service.handle(HostRequest::ResumeProject(ResumeProjectRequest {
        workspace_id: workspace_id(),
        project_id: ProjectId::new("missing-project")?,
        actor_id: "alice".to_owned(),
    }));
    assert!(matches!(missing, HostResponse::ProjectCard(None)));
    let wrong_workspace = service.handle(HostRequest::ListProjects(ListProjectsRequest {
        workspace_id: WorkspaceId::new("other")?,
        actor_id: "alice".to_owned(),
        states: Vec::new(),
        drafts_only: false,
    }));
    assert!(matches!(
        wrong_workspace,
        HostResponse::Error(error) if error.code == ErrorCode::WorkspaceMismatch
    ));
    let info = service.handle(HostRequest::Info);
    assert!(matches!(
        info,
        HostResponse::Info(info) if info.protocol_version == HOST_PROTOCOL_VERSION
    ));
    Ok(())
}

#[test]
fn r4_host_round_trip_covers_drafts_proposals_lifecycle_versions_and_backup(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("r4-host-roundtrip")?;
    let service = service(&directory);
    let project_id = ProjectId::new("host-project")?;
    let created = match create_project(&service, "host-project", "Host project") {
        HostResponse::ProjectCreated(result) => result,
        other => panic!("project create failed: {other:?}"),
    };
    let draft = match save_draft(
        &service,
        &project_id,
        &created.project.head_revision_id,
        "test",
        "host-draft",
    ) {
        HostResponse::DraftSaved(receipt) => receipt,
        other => panic!("draft save failed: {other:?}"),
    };
    let preview = service.handle(HostRequest::PreviewChange(PreviewChangeRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "test".to_owned(),
        base_revision_id: created.project.head_revision_id.clone(),
        targets: vec![DraftTarget::ProjectRoot],
        input_drafts: Vec::new(),
        commands: vec![CompositionCommand::AddScene {
            scene_id: autov_contracts::ids::SceneId::new("host-scene")?,
            duration: RationalTime::new(1, 1, 1)?,
        }],
    }));
    let proposal_id = match &preview {
        HostResponse::ProposalPreview(preview) => preview.proposal_id.clone(),
        other => panic!("proposal preview failed: {other:?}"),
    };
    let adopt_request = AdoptProposalRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "test".to_owned(),
        proposal_id,
        expected_base_revision_id: created.project.head_revision_id.clone(),
        expected_input_drafts: Vec::new(),
        idempotency_key: "host-adopt".to_owned(),
    };
    let adopted = service.handle(HostRequest::AdoptProposal(adopt_request.clone()));
    assert!(matches!(
        adopted,
        HostResponse::ProposalAdopted(ref result) if result.revision.is_some()
    ));
    let adopted_retry = service.handle(HostRequest::AdoptProposal(adopt_request));
    assert_eq!(adopted_retry, adopted);

    let named = service.handle(HostRequest::NameRevision(NameRevisionRequest {
        project_id: project_id.clone(),
        revision_id: None,
        label: "v1".to_owned(),
        actor: "test".to_owned(),
    }));
    let version = match &named {
        HostResponse::NamedVersion(version) => version.clone(),
        other => panic!("name revision failed: {other:?}"),
    };
    let versions = service.handle(HostRequest::ListNamedVersions {
        project_id: project_id.clone(),
    });
    assert!(matches!(
        versions,
        HostResponse::NamedVersions(versions) if versions.len() == 1 && versions[0].version_id == version.version_id
    ));

    let fork = service.handle(HostRequest::ForkProject(ForkProjectRequest {
        workspace_id: workspace_id(),
        source_project_id: project_id.clone(),
        source_revision_id: None,
        project_id: Some(ProjectId::new("forked-host-project")?),
        name: Some("Forked host project".to_owned()),
        actor: "test".to_owned(),
    }));
    assert!(matches!(
        fork,
        HostResponse::ProjectCopied(result) if result.project.name == "Forked host project"
    ));
    let restored_version = service.handle(HostRequest::RestoreNamedVersion(
        RestoreNamedVersionRequest {
            workspace_id: workspace_id(),
            source_project_id: project_id.clone(),
            version_id: version.version_id.clone(),
            project_id: Some(ProjectId::new("restored-host-version")?),
            name: Some("Restored host version".to_owned()),
            actor: "test".to_owned(),
        },
    ));
    assert!(matches!(
        restored_version,
        HostResponse::ProjectCopied(result) if result.project.name == "Restored host version"
    ));
    let origin = service.handle(HostRequest::GetProjectOrigin {
        project_id: ProjectId::new("forked-host-project")?,
    });
    assert!(matches!(
        origin,
        HostResponse::ProjectOrigin(Some(origin)) if origin.source_kind == autov_contracts::project::ProjectOriginKind::Copy
    ));

    let renamed = service.handle(HostRequest::RenameProject(RenameProjectRequest {
        project_id: project_id.clone(),
        expected_metadata_version: 1,
        name: "Renamed host project".to_owned(),
        actor: "test".to_owned(),
    }));
    assert!(matches!(
        renamed,
        HostResponse::Project(Some(project))
            if project.name == "Renamed host project" && project.metadata_version == 2
    ));
    let archived = service.handle(HostRequest::SetProjectState(SetProjectStateRequest {
        project_id: project_id.clone(),
        expected_metadata_version: 2,
        target_state: ProjectState::Archived,
        actor: "test".to_owned(),
    }));
    assert!(matches!(
        archived,
        HostResponse::Project(Some(project)) if project.state == ProjectState::Archived
    ));
    let stale_state = service.handle(HostRequest::SetProjectState(SetProjectStateRequest {
        project_id: project_id.clone(),
        expected_metadata_version: 2,
        target_state: ProjectState::Active,
        actor: "test".to_owned(),
    }));
    assert!(matches!(
        stale_state,
        HostResponse::Error(error) if error.code == ErrorCode::ProjectMetadataConflict
    ));

    let backup = service.handle(HostRequest::CreateProjectBackup(ProjectBackupRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        selected_draft_ids: vec![draft.draft_id.clone()],
        actor: "test".to_owned(),
    }));
    let backup = match backup {
        HostResponse::ProjectBackup(backup) => backup,
        other => panic!("project backup failed: {other:?}"),
    };
    assert_eq!(backup.state, ProjectState::Archived);
    assert_eq!(backup.revisions.len(), 2);
    assert_eq!(backup.named_versions.len(), 1);
    assert_eq!(backup.drafts.len(), 1);
    assert_eq!(backup.drafts[0].source_draft_id, draft.draft_id);

    let restored = service.handle(HostRequest::RestoreProjectBackup(Box::new(
        RestoreProjectBackupRequest {
            workspace_id: workspace_id(),
            backup,
            project_id: Some(ProjectId::new("host-backup-restored")?),
            name: Some("Host backup restored".to_owned()),
            actor: "test".to_owned(),
        },
    )));
    assert!(matches!(
        restored,
        HostResponse::ProjectBackupRestored(result)
            if result.project.name == "Host backup restored"
                && result.project.state == ProjectState::Archived
                && result.origin.source_kind == autov_contracts::project::ProjectOriginKind::Backup
    ));
    Ok(())
}

#[test]
fn resolved_timeline_projects_primary_gaps_and_track_clips(
) -> Result<(), Box<dyn std::error::Error>> {
    use autov_contracts::composition::{
        Canvas, Color, Composition, DurationSpec, PlacementMode, Scene, SequenceConstraint, Track,
        TrackItem, TrackItemSource, TrackKind,
    };
    use autov_contracts::ids::{SceneId, TrackId, TrackItemId};
    use autov_contracts::time::RationalTime;
    use autov_contracts::timeline::ResolveTimelineRequest;

    let directory = TestDir::new("r4-resolve-timeline")?;
    let service = service(&directory);
    let project_id = ProjectId::new("timeline-project")?;
    let a = SceneId::new("scene-a")?;
    let b = SceneId::new("scene-b")?;
    let mut composition = Composition::empty(Canvas::new(1920, 1080, Color::opaque(0, 0, 0))?)?;
    for (id, seconds) in [(a.clone(), 4), (b.clone(), 6)] {
        composition.scenes.push(Scene {
            id,
            duration: DurationSpec::fixed(RationalTime::new(seconds, 1, 1)?)?,
            layers: Vec::new(),
            animations: Vec::new(),
        });
    }
    composition.primary_scene_track.placement = PlacementMode::Sequential {
        ordered_refs: vec![a.clone(), b.clone()],
        constraints: vec![SequenceConstraint::Gap {
            after_scene: a.clone(),
            duration: RationalTime::new(2, 1, 1)?,
        }],
    };
    composition.tracks.push(Track {
        id: TrackId::new("audio-main")?,
        kind: TrackKind::Audio,
        z_order: 2,
        muted: true,
        locked: false,
        items: vec![TrackItem {
            id: TrackItemId::new("voice-1")?,
            source: TrackItemSource::Scene {
                scene_id: a.clone(),
            },
            start: RationalTime::new(10, 1, 1)?,
            duration: RationalTime::new(4, 1, 1)?,
            source_range: None,

            speed: Default::default(),
        }],
    });
    composition.validate()?;
    let created = match service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
        workspace_id: workspace_id(),
        project_id: Some(project_id.clone()),
        name: "Timeline project".to_owned(),
        goal: VideoGoalSpec::new("Timeline project"),
        initial_composition: Some(composition),
        actor: "test".to_owned(),
    }))) {
        HostResponse::ProjectCreated(created) => created,
        other => panic!("project create failed: {other:?}"),
    };
    let revision_id = created.initial_revision.revision_id.clone();
    let request = ResolveTimelineRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "test".to_owned(),
        revision_id: None,
    };
    let resolved = match service.handle(HostRequest::ResolveTimeline(request)) {
        HostResponse::ResolvedTimeline(view) => view,
        other => panic!("unexpected timeline response: {other:?}"),
    };
    assert_eq!(resolved.revision_id, revision_id);
    assert_eq!(resolved.total_duration, RationalTime::new(14, 1, 1)?);
    assert_eq!(resolved.primary_scene_track.placements.len(), 2);
    assert_eq!(resolved.primary_scene_track.placements[0].scene_id, a);
    assert_eq!(
        resolved.primary_scene_track.placements[0].start,
        RationalTime::new(0, 1, 1)?
    );
    assert_eq!(
        resolved.primary_scene_track.placements[1].start,
        RationalTime::new(6, 1, 1)?
    );
    assert_eq!(resolved.primary_scene_track.gaps.len(), 1);
    assert_eq!(resolved.primary_scene_track.gaps[0].after_scene, a);
    assert_eq!(
        resolved.primary_scene_track.gaps[0].duration,
        RationalTime::new(2, 1, 1)?
    );
    assert_eq!(resolved.tracks.len(), 1);
    assert_eq!(resolved.tracks[0].kind, TrackKind::Audio);
    assert_eq!(resolved.tracks[0].id, TrackId::new("audio-main")?);
    assert!(resolved.tracks[0].muted);
    assert_eq!(resolved.tracks[0].clips.len(), 1);
    let clip = &resolved.tracks[0].clips[0];
    assert_eq!(clip.item_id, TrackItemId::new("voice-1")?);
    assert_eq!(clip.start, RationalTime::new(10, 1, 1)?);
    assert_eq!(clip.end, RationalTime::new(14, 1, 1)?);
    assert!(matches!(clip.source, TrackItemSource::Scene { .. }));

    let explicit_revision = service.handle(HostRequest::ResolveTimeline(ResolveTimelineRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "test".to_owned(),
        revision_id: Some(revision_id),
    }));
    assert!(matches!(
        explicit_revision,
        HostResponse::ResolvedTimeline(_)
    ));

    let mismatch = service.handle(HostRequest::ResolveTimeline(ResolveTimelineRequest {
        workspace_id: WorkspaceId::new("other-workspace")?,
        project_id,
        actor_id: "test".to_owned(),
        revision_id: None,
    }));
    assert!(matches!(
        mismatch,
        HostResponse::Error(error) if error.code == ErrorCode::WorkspaceMismatch
    ));
    Ok(())
}
