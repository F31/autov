use autov_contracts::composition::PlacementMode;
use autov_contracts::editor::{EditorSelection, EditorView, SaveResumePositionRequest};
use autov_contracts::error::{CoreResult, ErrorCode};
use autov_contracts::ids::{ProjectId, RevisionId, SceneId, TrackId, WorkspaceId};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, VideoGoalSpec,
};
use autov_contracts::time::RationalTime;
use autov_core::editor::{get_resume_position, save_resume_position};
use autov_core::project::{apply_commands, create_project, get_project};
use autov_infra::SqliteUnitOfWork;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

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

    fn database(&self) -> PathBuf {
        self.path.join("autov.db")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn workspace_id() -> WorkspaceId {
    WorkspaceId::new("default").expect("workspace id")
}

fn project_id_for(value: &str) -> ProjectId {
    ProjectId::new(value).expect("project id")
}

fn scene_id() -> SceneId {
    SceneId::new("scene-1").expect("scene id")
}

fn create_request(project_id: ProjectId) -> CreateProjectRequest {
    CreateProjectRequest {
        workspace_id: workspace_id(),
        project_id: Some(project_id),
        name: "Resume position contract".to_owned(),
        goal: VideoGoalSpec::new("Resume position contract"),
        initial_composition: None,
        actor: "test".to_owned(),
    }
}

fn add_scene(
    uow: &mut SqliteUnitOfWork,
    project_id: &ProjectId,
    base_revision_id: RevisionId,
) -> CoreResult<RevisionId> {
    let result = apply_commands(
        uow,
        &ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id,
            idempotency_key: "resume-contract-scene".to_owned(),
            commands: vec![
                CompositionCommand::AddScene {
                    scene_id: scene_id(),
                    duration: RationalTime::new(1, 1, 1).expect("duration"),
                },
                CompositionCommand::SetPrimaryPlacement {
                    placement: PlacementMode::Sequential {
                        ordered_refs: vec![scene_id()],
                        constraints: Vec::new(),
                    },
                },
            ],
            actor: "test".to_owned(),
        },
        1_100,
    )?;
    Ok(result.revision_id)
}

fn position_request(
    project_id: &ProjectId,
    revision_id: &RevisionId,
    view: EditorView,
    selection: EditorSelection,
    playhead: RationalTime,
) -> SaveResumePositionRequest {
    SaveResumePositionRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "test".to_owned(),
        revision_id: revision_id.clone(),
        view,
        selection,
        playhead,
    }
}

#[test]
fn resume_position_persists_replaces_and_survives_restart() -> CoreResult<()> {
    let dir = TestDir::new("resume-position").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = project_id_for("resume-project");
    let created = create_project(&mut uow, &create_request(project_id.clone()), 1_000)?;
    let revision = add_scene(&mut uow, &project_id, created.initial_revision.revision_id)?;

    let initial = save_resume_position(
        &mut uow,
        &position_request(
            &project_id,
            &revision,
            EditorView::Brief,
            EditorSelection::ProjectRoot,
            RationalTime::zero(),
        ),
        1_200,
    )?;
    assert_eq!(initial.view, EditorView::Brief);
    assert_eq!(initial.selection, EditorSelection::ProjectRoot);

    let replacement = save_resume_position(
        &mut uow,
        &position_request(
            &project_id,
            &revision,
            EditorView::Storyboard,
            EditorSelection::Scene {
                scene_id: scene_id(),
            },
            RationalTime::new(1, 1, 2).expect("half second"),
        ),
        1_300,
    )?;
    assert_eq!(replacement.view, EditorView::Storyboard);
    assert_eq!(
        replacement.selection,
        EditorSelection::Scene {
            scene_id: scene_id()
        }
    );
    assert_eq!(replacement.updated_at_ms, 1_300);

    let project = get_project(&mut uow, &project_id)?.expect("project");
    assert_eq!(project.aggregate_version, 2);
    assert_eq!(project.metadata_version, 1);

    drop(uow);
    let mut reopened = SqliteUnitOfWork::open(dir.database())?;
    let recovered = get_resume_position(&mut reopened, &workspace_id(), &project_id, "test")?
        .expect("resume position");
    assert_eq!(recovered, replacement);
    assert_eq!(recovered.updated_at_ms, 1_300);
    Ok(())
}

#[test]
fn resume_position_validates_scope_revision_and_targets() -> CoreResult<()> {
    let dir = TestDir::new("resume-validation").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = project_id_for("resume-validation-project");
    let other_project = project_id_for("resume-other-project");
    let created = create_project(&mut uow, &create_request(project_id.clone()), 1_000)?;
    let revision = add_scene(&mut uow, &project_id, created.initial_revision.revision_id)?;
    let other = create_project(&mut uow, &create_request(other_project), 1_050)?;

    let mut wrong_workspace = position_request(
        &project_id,
        &revision,
        EditorView::Brief,
        EditorSelection::ProjectRoot,
        RationalTime::zero(),
    );
    wrong_workspace.workspace_id = WorkspaceId::new("other")?;
    let error = save_resume_position(&mut uow, &wrong_workspace, 1_200)
        .expect_err("a workspace mismatch must be rejected");
    assert_eq!(error.code, ErrorCode::WorkspaceMismatch);

    let wrong_revision = position_request(
        &project_id,
        &other.initial_revision.revision_id,
        EditorView::Brief,
        EditorSelection::ProjectRoot,
        RationalTime::zero(),
    );
    let error = save_resume_position(&mut uow, &wrong_revision, 1_250)
        .expect_err("a revision from another project must be rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let missing_scene = position_request(
        &project_id,
        &revision,
        EditorView::Storyboard,
        EditorSelection::Scene {
            scene_id: SceneId::new("missing-scene")?,
        },
        RationalTime::zero(),
    );
    let error = save_resume_position(&mut uow, &missing_scene, 1_300)
        .expect_err("a missing scene must be rejected");
    assert_eq!(error.code, ErrorCode::TargetMissing);

    let missing_object = position_request(
        &project_id,
        &revision,
        EditorView::Animation,
        EditorSelection::Object {
            scene_id: scene_id(),
            object_id: "missing-object".to_owned(),
        },
        RationalTime::zero(),
    );
    let error = save_resume_position(&mut uow, &missing_object, 1_350)
        .expect_err("a missing object must be rejected");
    assert_eq!(error.code, ErrorCode::TargetMissing);

    let missing_track = position_request(
        &project_id,
        &revision,
        EditorView::Timeline,
        EditorSelection::Clip {
            track_id: TrackId::new("missing-track")?,
            clip_id: None,
        },
        RationalTime::zero(),
    );
    let error = save_resume_position(&mut uow, &missing_track, 1_400)
        .expect_err("a missing track must be rejected");
    assert_eq!(error.code, ErrorCode::TargetMissing);

    let invalid_object = position_request(
        &project_id,
        &revision,
        EditorView::Animation,
        EditorSelection::Object {
            scene_id: scene_id(),
            object_id: "not a valid id".to_owned(),
        },
        RationalTime::zero(),
    );
    let error = save_resume_position(&mut uow, &invalid_object, 1_450)
        .expect_err("an invalid object identifier must be rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    assert!(get_resume_position(&mut uow, &workspace_id(), &project_id, "test")?.is_none());
    Ok(())
}
