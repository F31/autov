use autov_contracts::capability::FontResource;
use autov_contracts::composition::{
    Color, Composition, Layer, LayerContent, PlacementMode, RectLayer, Transform,
};
use autov_contracts::content::ContentHash;
use autov_contracts::draft::{DraftKind, DraftTarget, SaveDraftRequest};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{GrantId, LayerId, ProjectId, RevisionId, SceneId, WorkspaceId};
use autov_contracts::job::{
    AttemptState, JobNodeAttempt, JobState, RemoteOperation, RemoteOperationState,
};
use autov_contracts::policy::{ApprovalGrant, AuthorizationAction, GrantIssuer};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, ForkProjectRequest,
    NameRevisionRequest, ProjectOriginKind, ProjectState, RenameProjectRequest,
    RestoreNamedVersionRequest, SetProjectStateRequest, UpdateProjectGoalRequest, VideoGoalSpec,
};
use autov_contracts::time::{Fps, RationalTime};
use autov_core::compiler::ProductionCompileInput;
use autov_core::draft::{list_editing_drafts, save_draft};
use autov_core::job::{cancel_job, get_job};
use autov_core::plan::{create_production_plan, start_production};
use autov_core::project::{
    apply_commands, create_project, fork_project, get_project, get_revision, list_named_versions,
    name_revision, rename_project, restore_named_version, set_project_state, update_project_goal,
};
use autov_core::transaction::within_transaction;
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
use rusqlite::Connection;
use std::collections::BTreeSet;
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

fn other_workspace_id() -> WorkspaceId {
    WorkspaceId::new("other").expect("other workspace id")
}

fn project_id_for(value: &str) -> ProjectId {
    ProjectId::new(value).expect("project id")
}

fn scene_id() -> SceneId {
    SceneId::new("scene-1").expect("scene id")
}

fn layer_id() -> LayerId {
    LayerId::new("layer-1").expect("layer id")
}

fn create_request(project_id: ProjectId) -> CreateProjectRequest {
    CreateProjectRequest {
        workspace_id: workspace_id(),
        project_id: Some(project_id),
        name: "Lifecycle contract".to_owned(),
        goal: VideoGoalSpec::new("Lifecycle contract"),
        initial_composition: None,
        actor: "test".to_owned(),
    }
}

fn scene_commands() -> Vec<CompositionCommand> {
    vec![
        CompositionCommand::AddScene {
            scene_id: scene_id(),
            duration: RationalTime::new(1, 1, 1).expect("duration"),
        },
        CompositionCommand::AddLayer {
            scene_id: scene_id(),
            layer: Layer {
                id: layer_id(),
                parent: None,
                transform: Transform::default(),
                opacity: 1.0,
                content: LayerContent::Rect(RectLayer {
                    width: 16.0,
                    height: 9.0,
                    color: Color::opaque(20, 30, 40),
                    corner_radius: 0.0,
                }),

                clip_rect: None,

                overlay_role: None,

                overlay_target: None,
            },
        },
        CompositionCommand::SetPrimaryPlacement {
            placement: PlacementMode::Sequential {
                ordered_refs: vec![scene_id()],
                constraints: Vec::new(),
            },
        },
    ]
}

fn apply_scene(
    uow: &mut SqliteUnitOfWork,
    project_id: &ProjectId,
    base_revision_id: RevisionId,
    key: &str,
    now_ms: i64,
) -> CoreResult<RevisionId> {
    let result = apply_commands(
        uow,
        &ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id,
            idempotency_key: key.to_owned(),
            commands: scene_commands(),
            actor: "test".to_owned(),
        },
        now_ms,
    )?;
    Ok(result.revision_id)
}

fn apply_opacity(
    uow: &mut SqliteUnitOfWork,
    project_id: &ProjectId,
    base_revision_id: RevisionId,
    key: &str,
    now_ms: i64,
) -> CoreResult<RevisionId> {
    let result = apply_commands(
        uow,
        &ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id,
            idempotency_key: key.to_owned(),
            commands: vec![CompositionCommand::SetLayerOpacity {
                scene_id: scene_id(),
                layer_id: layer_id(),
                opacity: 0.5,
            }],
            actor: "test".to_owned(),
        },
        now_ms,
    )?;
    Ok(result.revision_id)
}

fn production_input() -> ProductionCompileInput {
    ProductionCompileInput {
        fps: Fps::new(30, 1).expect("fps"),
        fonts: vec![FontResource {
            family: "Noto Sans SC".to_owned(),
            path: "unused.ttf".to_owned(),
            sha256: ContentHash::from_bytes(b"font"),
        }],
        video_codec: None,

        audio_sample_rate: None,
    }
}

fn state_request(
    project_id: &ProjectId,
    expected_metadata_version: u64,
    target_state: ProjectState,
) -> SetProjectStateRequest {
    SetProjectStateRequest {
        project_id: project_id.clone(),
        expected_metadata_version,
        target_state,
        actor: "test".to_owned(),
    }
}

#[test]
fn metadata_version_is_independent_and_archived_projects_are_read_only() -> CoreResult<()> {
    let dir = TestDir::new("project-lifecycle-version").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = project_id_for("project-lifecycle-version");
    let created = create_project(&mut uow, &create_request(project_id.clone()), 1_000)?;
    assert_eq!(created.project.state, ProjectState::Active);
    assert_eq!(created.project.metadata_version, 1);

    let revision = apply_scene(
        &mut uow,
        &project_id,
        created.initial_revision.revision_id.clone(),
        "scene",
        1_100,
    )?;
    let project = get_project(&mut uow, &project_id)?.expect("project");
    assert_eq!(project.aggregate_version, 2);
    assert_eq!(project.metadata_version, 1);

    let renamed = rename_project(
        &mut uow,
        &RenameProjectRequest {
            project_id: project_id.clone(),
            expected_metadata_version: 1,
            name: "Renamed project".to_owned(),
            actor: "test".to_owned(),
        },
        1_200,
    )?;
    assert_eq!(renamed.name, "Renamed project");
    assert_eq!(renamed.metadata_version, 2);
    assert_eq!(renamed.aggregate_version, 2);

    let error = rename_project(
        &mut uow,
        &RenameProjectRequest {
            project_id: project_id.clone(),
            expected_metadata_version: 1,
            name: "Stale write".to_owned(),
            actor: "test".to_owned(),
        },
        1_250,
    )
    .expect_err("stale metadata version must fail");
    assert_eq!(error.code, ErrorCode::ProjectMetadataConflict);

    let archived = set_project_state(
        &mut uow,
        &state_request(&project_id, 2, ProjectState::Archived),
        1_300,
    )?;
    assert_eq!(archived.state, ProjectState::Archived);
    assert_eq!(archived.metadata_version, 3);
    assert_eq!(archived.aggregate_version, 2);

    let error = apply_commands(
        &mut uow,
        &ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id: revision.clone(),
            idempotency_key: "blocked".to_owned(),
            commands: vec![CompositionCommand::SetLayerOpacity {
                scene_id: scene_id(),
                layer_id: layer_id(),
                opacity: 0.25,
            }],
            actor: "test".to_owned(),
        },
        1_350,
    )
    .expect_err("archived project must reject commands");
    assert_eq!(error.code, ErrorCode::ProjectReadOnly);

    let error = name_revision(
        &mut uow,
        &NameRevisionRequest {
            project_id: project_id.clone(),
            revision_id: Some(revision.clone()),
            label: "blocked".to_owned(),
            actor: "test".to_owned(),
        },
        1_360,
    )
    .expect_err("archived project must reject named versions");
    assert_eq!(error.code, ErrorCode::ProjectReadOnly);

    let error = set_project_state(
        &mut uow,
        &state_request(&project_id, 2, ProjectState::Active),
        1_370,
    )
    .expect_err("stale state change must fail");
    assert_eq!(error.code, ErrorCode::ProjectMetadataConflict);

    let active = set_project_state(
        &mut uow,
        &state_request(&project_id, 3, ProjectState::Active),
        1_400,
    )?;
    assert_eq!(active.state, ProjectState::Active);
    assert_eq!(active.metadata_version, 4);

    let next_revision = apply_opacity(&mut uow, &project_id, revision, "after-restore", 1_450)?;
    let project = get_project(&mut uow, &project_id)?.expect("project");
    assert_eq!(project.head_revision_id, next_revision);
    assert_eq!(project.aggregate_version, 3);
    assert_eq!(project.metadata_version, 4);
    Ok(())
}

#[test]
fn active_job_blocks_recycle_and_archived_projects_reject_new_production() -> CoreResult<()> {
    let dir = TestDir::new("project-lifecycle-busy").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = project_id_for("project-lifecycle-busy");
    let created = create_project(&mut uow, &create_request(project_id.clone()), 2_000)?;
    apply_scene(
        &mut uow,
        &project_id,
        created.initial_revision.revision_id.clone(),
        "scene",
        2_100,
    )?;
    let blobs = FileBlobStore::open(dir.path.join(".autov"))?;
    let plan = create_production_plan(&mut uow, &blobs, &project_id, None, &production_input())?;
    let started = start_production(
        &mut uow,
        &plan.plan_id,
        "test",
        "lifecycle-production",
        &[],
        2_200,
    )?;
    assert_eq!(started.job.state, JobState::Queued);

    let archived = set_project_state(
        &mut uow,
        &state_request(&project_id, 1, ProjectState::Archived),
        2_300,
    )?;
    assert_eq!(archived.state, ProjectState::Archived);
    let job = get_job(&mut uow, &started.job.job_id)?.expect("job must remain");
    assert_eq!(
        job.state,
        JobState::Queued,
        "archiving must not cancel jobs"
    );

    let error = set_project_state(
        &mut uow,
        &state_request(&project_id, 2, ProjectState::Recycled),
        2_350,
    )
    .expect_err("active jobs must block recycle");
    assert_eq!(error.code, ErrorCode::ProjectBusy);

    let error = create_production_plan(&mut uow, &blobs, &project_id, None, &production_input())
        .expect_err("archived project must reject new plans");
    assert_eq!(error.code, ErrorCode::ProjectReadOnly);

    let error = start_production(
        &mut uow,
        &plan.plan_id,
        "test",
        "lifecycle-production-second",
        &[],
        2_360,
    )
    .expect_err("archived project must reject new jobs");
    assert_eq!(error.code, ErrorCode::ProjectReadOnly);

    cancel_job(&mut uow, &started.job.job_id, 2_400)?;
    let cancelled = get_job(&mut uow, &started.job.job_id)?.expect("cancelled job must remain");
    assert_eq!(cancelled.state, JobState::Cancelled);

    let node_id = plan.contract.graph.nodes[0].node_id.clone();
    let remote = RemoteOperation {
        operation_id: "remote-lifecycle".to_owned(),
        job_id: started.job.job_id.clone(),
        plan_node_id: node_id.clone(),
        attempt_no: 1,
        lease_epoch: 1,
        provider: "test".to_owned(),
        request_fingerprint: ContentHash::from_bytes(b"remote"),
        provider_task_id: None,
        state: RemoteOperationState::Unknown,
        budget_entry_id: "budget-lifecycle".to_owned(),
        created_at_ms: 2_420,
        updated_at_ms: 2_420,
        resolved_at_ms: None,
        error: None,
    };
    within_transaction(&mut uow, |repositories| {
        repositories.jobs().insert_attempt(&JobNodeAttempt {
            job_id: started.job.job_id.clone(),
            plan_node_id: node_id.clone(),
            attempt_no: 1,
            state: AttemptState::Claimed,
            lease_epoch: 1,
            lease_ref: None,
            checkpoint_ref: None,
            result_refs: Vec::new(),
            error: None,
            started_at_ms: Some(2_410),
            ended_at_ms: None,
        })?;
        repositories.jobs().insert_remote_operation(&remote)
    })?;
    let error = set_project_state(
        &mut uow,
        &state_request(&project_id, 2, ProjectState::Recycled),
        2_430,
    )
    .expect_err("unknown remote operations must block recycle");
    assert_eq!(error.code, ErrorCode::ProjectBusy);
    let mut resolved_remote = remote;
    resolved_remote.state = RemoteOperationState::Failed;
    resolved_remote.updated_at_ms = 2_440;
    resolved_remote.resolved_at_ms = Some(2_440);
    within_transaction(&mut uow, |repositories| {
        repositories
            .jobs()
            .update_remote_operation(&resolved_remote)
    })?;

    let recycled = set_project_state(
        &mut uow,
        &state_request(&project_id, 2, ProjectState::Recycled),
        2_450,
    )?;
    assert_eq!(recycled.state, ProjectState::Recycled);
    assert_eq!(recycled.metadata_version, 3);
    assert_eq!(recycled.recycled_from_state, Some(ProjectState::Archived));

    let error = set_project_state(
        &mut uow,
        &state_request(&project_id, 3, ProjectState::Archived),
        2_460,
    )
    .expect_err("recycled project must be restored before archiving");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let restored = set_project_state(
        &mut uow,
        &state_request(&project_id, 3, ProjectState::Active),
        2_500,
    )?;
    assert_eq!(restored.state, ProjectState::Active);
    assert_eq!(restored.metadata_version, 4);
    assert_eq!(restored.recycled_from_state, None);
    assert_eq!(
        get_job(&mut uow, &started.job.job_id)?
            .expect("job remains after restore")
            .state,
        JobState::Cancelled
    );

    let forked = fork_project(
        &mut uow,
        &ForkProjectRequest {
            workspace_id: workspace_id(),
            source_project_id: project_id.clone(),
            source_revision_id: None,
            project_id: Some(project_id_for("project-lifecycle-fork")),
            name: Some("Forked project".to_owned()),
            actor: "test".to_owned(),
        },
        2_600,
    )?;
    assert_eq!(forked.origin.source_kind, ProjectOriginKind::Copy);
    within_transaction(&mut uow, |repositories| {
        let plans = repositories.plans().list_plans()?;
        assert!(
            plans
                .iter()
                .all(|plan| plan.contract.scope.project_id() == Some(&project_id)),
            "fork must not copy plans or jobs"
        );
        Ok(())
    })?;
    assert_eq!(
        get_project(&mut uow, &forked.project.project_id)?
            .expect("forked project")
            .state,
        ProjectState::Active
    );
    Ok(())
}

#[test]
fn named_version_restore_creates_a_copy_and_keeps_the_source_unchanged() -> CoreResult<()> {
    let dir = TestDir::new("project-lifecycle-named").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = project_id_for("project-lifecycle-named");
    let created = create_project(&mut uow, &create_request(project_id.clone()), 3_000)?;
    let revision_one = apply_scene(
        &mut uow,
        &project_id,
        created.initial_revision.revision_id.clone(),
        "scene",
        3_100,
    )?;
    let first_snapshot = get_snapshot(&mut uow, &revision_one)?;
    let named = name_revision(
        &mut uow,
        &NameRevisionRequest {
            project_id: project_id.clone(),
            revision_id: Some(revision_one.clone()),
            label: "review-v1".to_owned(),
            actor: "test".to_owned(),
        },
        3_200,
    )?;
    let revision_two = apply_opacity(
        &mut uow,
        &project_id,
        revision_one.clone(),
        "continue",
        3_300,
    )?;
    let second_snapshot = get_snapshot(&mut uow, &revision_two)?;
    assert_ne!(first_snapshot, second_snapshot);
    let draft = save_draft(
        &mut uow,
        &SaveDraftRequest {
            workspace_id: workspace_id(),
            project_id: project_id.clone(),
            actor_id: "test".to_owned(),
            kind: DraftKind::Script,
            target: DraftTarget::ProjectRoot,
            base_revision_id: revision_two.clone(),
            expected_seq: 0,
            payload: serde_json::json!({"script": "source draft"}),
            asset_refs: Vec::new(),
            request_key: "v096-t03-source-draft".to_owned(),
        },
        3_250,
    )?;
    within_transaction(&mut uow, |repositories| {
        repositories.policy().insert_grant(&ApprovalGrant {
            grant_id: GrantId::new("v096-t03-source-grant")?,
            workspace_id: workspace_id(),
            project_id: Some(project_id.clone()),
            actor: "test".to_owned(),
            action: AuthorizationAction::Export,
            issuer: GrantIssuer::TrustedLocalUser,
            plan_id: None,
            plan_hash: None,
            agent_run_id: None,
            data_classes: BTreeSet::new(),
            destinations: BTreeSet::new(),
            cost_upper_bound: 0,
            resource_limits: None,
            issued_at_ms: 3_260,
            expires_at_ms: None,
            policy_epoch: 1,
            remaining_uses: 1,
            revoked: false,
            revoked_at_ms: None,
        })
    })?;

    let source_before = get_project(&mut uow, &project_id)?.expect("source project");
    let restored = restore_named_version(
        &mut uow,
        &RestoreNamedVersionRequest {
            workspace_id: workspace_id(),
            source_project_id: project_id.clone(),
            version_id: named.version_id.clone(),
            project_id: Some(project_id_for("project-lifecycle-restored")),
            name: Some("Restored project".to_owned()),
            actor: "test".to_owned(),
        },
        3_400,
    )?;
    assert_eq!(restored.project.state, ProjectState::Active);
    assert_eq!(restored.project.metadata_version, 1);
    assert_eq!(restored.initial_revision.revision_number, 1);
    assert_eq!(restored.initial_revision.composition, first_snapshot);
    assert_eq!(restored.origin.source_kind, ProjectOriginKind::NamedVersion);
    assert_eq!(
        restored.origin.source_named_version_id.as_ref(),
        Some(&named.version_id)
    );

    let source_after = get_project(&mut uow, &project_id)?.expect("source project");
    assert_eq!(source_after.head_revision_id, revision_two);
    assert_eq!(source_after.name, source_before.name);
    assert_eq!(list_named_versions(&mut uow, &project_id)?.len(), 1);
    assert!(list_named_versions(&mut uow, &restored.project.project_id)?.is_empty());
    let source_drafts = list_editing_drafts(&mut uow, &workspace_id(), &project_id, "test")?;
    assert!(source_drafts
        .iter()
        .any(|item| item.draft_id == draft.draft_id));
    assert!(
        list_editing_drafts(
            &mut uow,
            &workspace_id(),
            &restored.project.project_id,
            "test"
        )?
        .is_empty(),
        "the restored copy must not inherit source drafts"
    );
    let connection = Connection::open(dir.database()).map_err(|error| {
        CoreError::new(
            ErrorCode::Database,
            format!("open lifecycle database: {error}"),
        )
    })?;
    let source_grant = within_transaction(&mut uow, |repositories| {
        repositories
            .policy()
            .get_grant(&GrantId::new("v096-t03-source-grant")?)
    })?
    .expect("source grant remains");
    assert_eq!(source_grant.project_id, Some(project_id.clone()));
    let total_grants: i64 = connection
        .query_row("SELECT COUNT(*) FROM policy_grants", [], |row| row.get(0))
        .map_err(|error| {
            CoreError::new(
                ErrorCode::Database,
                format!("count lifecycle grants: {error}"),
            )
        })?;
    assert_eq!(
        total_grants, 1,
        "the source grant must remain and the restored copy must not inherit usable authorization"
    );

    let forked = fork_project(
        &mut uow,
        &ForkProjectRequest {
            workspace_id: workspace_id(),
            source_project_id: project_id.clone(),
            source_revision_id: Some(revision_two.clone()),
            project_id: Some(project_id_for("project-lifecycle-copy")),
            name: Some("Copied project".to_owned()),
            actor: "test".to_owned(),
        },
        3_500,
    )?;
    assert_eq!(forked.initial_revision.composition, second_snapshot);
    assert_eq!(forked.origin.source_kind, ProjectOriginKind::Copy);
    assert_eq!(forked.origin.source_named_version_id, None);

    let request = ForkProjectRequest {
        workspace_id: other_workspace_id(),
        source_project_id: project_id.clone(),
        source_revision_id: None,
        project_id: Some(project_id_for("project-lifecycle-cross")),
        name: None,
        actor: "test".to_owned(),
    };
    let error =
        fork_project(&mut uow, &request, 3_600).expect_err("cross-workspace fork must be rejected");
    assert_eq!(error.code, ErrorCode::WorkspaceMismatch);
    let error = restore_named_version(
        &mut uow,
        &RestoreNamedVersionRequest {
            workspace_id: other_workspace_id(),
            source_project_id: project_id,
            version_id: named.version_id,
            project_id: Some(project_id_for("project-lifecycle-cross-restore")),
            name: Some("Forbidden".to_owned()),
            actor: "test".to_owned(),
        },
        3_700,
    )
    .expect_err("cross-workspace restore must be rejected");
    assert_eq!(error.code, ErrorCode::WorkspaceMismatch);
    Ok(())
}

#[test]
fn restore_revalidates_the_project_head_reference() -> CoreResult<()> {
    let dir = TestDir::new("project-lifecycle-reference").expect("temp dir");
    let database = dir.database();
    let mut uow = SqliteUnitOfWork::open(&database)?;
    let project_id = project_id_for("project-lifecycle-reference");
    let created = create_project(&mut uow, &create_request(project_id.clone()), 4_000)?;
    let revision = apply_scene(
        &mut uow,
        &project_id,
        created.initial_revision.revision_id.clone(),
        "scene",
        4_100,
    )?;
    set_project_state(
        &mut uow,
        &state_request(&project_id, 1, ProjectState::Archived),
        4_200,
    )?;
    drop(uow);

    let connection = Connection::open(&database).expect("raw sqlite");
    connection
        .execute(
            "DELETE FROM project_idempotency WHERE revision_id = ?1",
            rusqlite::params![revision.as_str()],
        )
        .expect("remove idempotency references");
    connection
        .execute(
            "DELETE FROM project_revisions WHERE revision_id = ?1",
            rusqlite::params![revision.as_str()],
        )
        .expect("remove head revision");
    drop(connection);

    let mut uow = SqliteUnitOfWork::open(&database)?;
    let error = set_project_state(
        &mut uow,
        &state_request(&project_id, 2, ProjectState::Active),
        4_300,
    )
    .expect_err("restore must reject a missing head revision");
    assert_eq!(error.code, ErrorCode::MissingInput);
    assert_eq!(
        get_project(&mut uow, &project_id)?
            .expect("project remains archived")
            .state,
        ProjectState::Archived
    );
    Ok(())
}

fn get_snapshot(uow: &mut SqliteUnitOfWork, revision_id: &RevisionId) -> CoreResult<Composition> {
    let revision = get_revision(uow, revision_id)?
        .ok_or_else(|| CoreError::new(ErrorCode::MissingInput, "revision snapshot is missing"))?;
    Ok(revision.composition)
}

#[test]
fn update_project_goal_uses_metadata_cas_without_touching_revision() -> CoreResult<()> {
    let dir = TestDir::new("project-goal-update").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = project_id_for("project-goal-update");
    let created = create_project(&mut uow, &create_request(project_id.clone()), 1_000)?;
    let initial_revision_id = created.initial_revision.revision_id.clone();
    assert_eq!(created.project.metadata_version, 1);

    let mut goal = VideoGoalSpec::new("Updated creative goal");
    goal.description = Some("Updated description".to_owned());
    goal.target_fps = Some(Fps::new(30, 1).expect("fps"));
    goal.target_width = Some(1920);
    goal.target_height = Some(1080);
    goal.target_duration = Some(RationalTime::new(60, 1, 1).expect("duration"));
    goal.audience = Some("course learners".to_owned());
    goal.style = Some("concise technical".to_owned());
    goal.narration_enabled = Some(true);
    goal.subtitle_enabled = Some(false);

    let updated = update_project_goal(
        &mut uow,
        &UpdateProjectGoalRequest {
            project_id: project_id.clone(),
            expected_metadata_version: 1,
            goal: goal.clone(),
            actor: "test".to_owned(),
        },
        1_200,
    )?;
    assert_eq!(updated.goal, goal);
    assert_eq!(updated.metadata_version, 2);
    assert_eq!(updated.aggregate_version, created.project.aggregate_version);
    assert_eq!(updated.head_revision_id, initial_revision_id);
    let revision =
        get_revision(&mut uow, &initial_revision_id)?.expect("initial revision remains readable");
    assert_eq!(revision.revision_id, initial_revision_id);
    assert_eq!(
        revision.revision_number,
        created.initial_revision.revision_number
    );

    let stale = update_project_goal(
        &mut uow,
        &UpdateProjectGoalRequest {
            project_id: project_id.clone(),
            expected_metadata_version: 1,
            goal: VideoGoalSpec::new("Stale goal"),
            actor: "test".to_owned(),
        },
        1_250,
    )
    .expect_err("stale goal update must conflict");
    assert_eq!(stale.code, ErrorCode::ProjectMetadataConflict);

    let mut invalid = goal;
    invalid.target_duration = Some(RationalTime {
        ticks: 0,
        timebase_num: 1,
        timebase_den: 1,
    });
    let error = update_project_goal(
        &mut uow,
        &UpdateProjectGoalRequest {
            project_id,
            expected_metadata_version: 2,
            goal: invalid,
            actor: "test".to_owned(),
        },
        1_300,
    )
    .expect_err("zero target duration must fail validation");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    Ok(())
}
