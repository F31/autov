use autov_contracts::composition::{
    Color, Layer, LayerContent, LockedProperty, ManualLock, PlacementMode, TextLayer, Transform,
};
use autov_contracts::draft::{DraftKind, DraftSaveReceipt, DraftTarget, SaveDraftRequest};
use autov_contracts::error::{CoreResult, ErrorCode};
use autov_contracts::ids::{DraftId, LayerId, ProjectId, RevisionId, SceneId, WorkspaceId};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, ProjectState,
    SetProjectStateRequest, VideoGoalSpec,
};
use autov_contracts::proposal::{
    AdoptProposalRequest, DismissProposalRequest, PreviewChangeRequest, ProposalDisposition,
};
use autov_contracts::time::RationalTime;
use autov_core::draft::{get_editing_draft, list_editing_drafts, save_draft};
use autov_core::project::{apply_commands, create_project, get_project, set_project_state};
use autov_core::proposal::{
    adopt_proposal, dismiss_proposal, get_proposal, list_proposals, preview_change,
};
use autov_infra::SqliteUnitOfWork;
use rusqlite::Connection;
use serde_json::{json, Value};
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

fn project_id() -> ProjectId {
    ProjectId::new("proposal-project").expect("project id")
}

fn scene_id() -> SceneId {
    SceneId::new("scene-1").expect("scene id")
}

fn layer_id() -> LayerId {
    LayerId::new("title").expect("layer id")
}

fn text_layer() -> Layer {
    Layer {
        id: layer_id(),
        parent: None,
        transform: Transform::default(),
        opacity: 1.0,
        content: LayerContent::Text(TextLayer {
            text: "Hello".to_owned(),
            font_family: "Noto Sans SC".to_owned(),
            font_fallbacks: vec!["Segoe UI Symbol".to_owned()],
            font_size: 48.0,
            color: Color::opaque(255, 255, 255),
            max_width: Some(600.0),
            line_height: None,
        }),

        clip_rect: None,

        overlay_role: None,

        overlay_target: None,
    }
}

fn create_request() -> CreateProjectRequest {
    CreateProjectRequest {
        workspace_id: workspace_id(),
        project_id: Some(project_id()),
        name: "Proposal contract".to_owned(),
        goal: VideoGoalSpec::new("Proposal contract"),
        initial_composition: None,
        actor: "test".to_owned(),
    }
}

fn setup_project(uow: &mut SqliteUnitOfWork, now_ms: i64) -> CoreResult<RevisionId> {
    let created = create_project(uow, &create_request(), now_ms)?;
    let applied = apply_commands(
        uow,
        &ApplyCommandsRequest {
            project_id: project_id(),
            base_revision_id: created.initial_revision.revision_id,
            idempotency_key: "proposal-setup".to_owned(),
            commands: vec![
                CompositionCommand::AddScene {
                    scene_id: scene_id(),
                    duration: RationalTime::new(1, 1, 1).expect("duration"),
                },
                CompositionCommand::AddLayer {
                    scene_id: scene_id(),
                    layer: text_layer(),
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
        now_ms + 100,
    )?;
    Ok(applied.revision_id)
}

fn set_canvas(
    uow: &mut SqliteUnitOfWork,
    base_revision_id: RevisionId,
    key: &str,
    now_ms: i64,
) -> CoreResult<RevisionId> {
    let applied = apply_commands(
        uow,
        &ApplyCommandsRequest {
            project_id: project_id(),
            base_revision_id,
            idempotency_key: key.to_owned(),
            commands: vec![CompositionCommand::SetCanvas {
                width: 1280,
                height: 720,
                background: Color::opaque(0, 0, 0),
            }],
            actor: "test".to_owned(),
        },
        now_ms,
    )?;
    Ok(applied.revision_id)
}

fn add_text_lock(
    uow: &mut SqliteUnitOfWork,
    base_revision_id: RevisionId,
    now_ms: i64,
) -> CoreResult<RevisionId> {
    let applied = apply_commands(
        uow,
        &ApplyCommandsRequest {
            project_id: project_id(),
            base_revision_id,
            idempotency_key: "proposal-lock".to_owned(),
            commands: vec![CompositionCommand::AddManualLock {
                lock: ManualLock {
                    scene_id: scene_id(),
                    layer_id: Some(layer_id()),
                    component_instance_id: None,
                    slot_name: None,
                    subobject_id: None,
                    override_property: None,
                    property: LockedProperty::Text,
                },
            }],
            actor: "test".to_owned(),
        },
        now_ms,
    )?;
    Ok(applied.revision_id)
}

#[allow(clippy::too_many_arguments)]
fn save_draft_receipt(
    uow: &mut SqliteUnitOfWork,
    base_revision_id: &RevisionId,
    kind: DraftKind,
    target: DraftTarget,
    payload: Value,
    actor: &str,
    request_key: &str,
    now_ms: i64,
) -> CoreResult<DraftSaveReceipt> {
    save_draft(
        uow,
        &SaveDraftRequest {
            workspace_id: workspace_id(),
            project_id: project_id(),
            actor_id: actor.to_owned(),
            kind,
            target,
            base_revision_id: base_revision_id.clone(),
            expected_seq: 0,
            payload,
            asset_refs: Vec::new(),
            request_key: request_key.to_owned(),
        },
        now_ms,
    )
}

fn preview_request(
    base_revision_id: &RevisionId,
    targets: Vec<DraftTarget>,
    input_drafts: Vec<DraftId>,
    commands: Vec<CompositionCommand>,
    actor: &str,
) -> PreviewChangeRequest {
    PreviewChangeRequest {
        workspace_id: workspace_id(),
        project_id: project_id(),
        actor_id: actor.to_owned(),
        base_revision_id: base_revision_id.clone(),
        targets,
        input_drafts,
        commands,
    }
}

fn text_command(text: &str) -> Vec<CompositionCommand> {
    vec![CompositionCommand::SetLayerText {
        scene_id: scene_id(),
        layer_id: layer_id(),
        text: text.to_owned(),
    }]
}

fn adoption_request(
    proposal_id: autov_contracts::ids::ProposalId,
    base_revision_id: &RevisionId,
    expected_inputs: Vec<autov_contracts::proposal::ProposalInputDraft>,
    key: &str,
) -> AdoptProposalRequest {
    AdoptProposalRequest {
        workspace_id: workspace_id(),
        project_id: project_id(),
        actor_id: "test".to_owned(),
        proposal_id,
        expected_base_revision_id: base_revision_id.clone(),
        expected_input_drafts: expected_inputs,
        idempotency_key: key.to_owned(),
    }
}

fn draft_exists(uow: &mut SqliteUnitOfWork, draft_id: &DraftId) -> CoreResult<bool> {
    Ok(
        list_editing_drafts(uow, &workspace_id(), &project_id(), "test")?
            .iter()
            .any(|draft| &draft.draft_id == draft_id),
    )
}

#[test]
fn preview_and_adopt_create_one_revision_consume_only_matching_draft_and_replay() -> CoreResult<()>
{
    let dir = TestDir::new("proposal-adopt").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let base = setup_project(&mut uow, 1_000)?;
    let draft_a = save_draft_receipt(
        &mut uow,
        &base,
        DraftKind::Script,
        DraftTarget::Scene {
            scene_id: scene_id(),
        },
        json!({"script": "A"}),
        "test",
        "draft-a",
        1_100,
    )?;
    let draft_b = save_draft_receipt(
        &mut uow,
        &base,
        DraftKind::Storyboard,
        DraftTarget::ProjectRoot,
        json!({"cards": []}),
        "test",
        "draft-b",
        1_200,
    )?;

    let preview = preview_change(
        &mut uow,
        &preview_request(
            &base,
            vec![DraftTarget::Scene {
                scene_id: scene_id(),
            }],
            vec![draft_a.draft_id.clone()],
            text_command("Changed"),
            "test",
        ),
        2_000,
    )?;
    assert_eq!(preview.disposition, ProposalDisposition::Pending);
    assert_eq!(preview.input_drafts.len(), 1);
    assert_eq!(preview.input_drafts[0].draft_id, draft_a.draft_id);
    assert!(preview
        .changed_objects
        .iter()
        .any(|changed| changed.kind == "text"));
    assert_eq!(preview.affected_scene_ids, vec![scene_id()]);
    assert!(preview.warnings.is_empty());
    let before_adopt = get_project(&mut uow, &project_id())?.expect("project before adopt");
    assert_eq!(before_adopt.head_revision_id, base);
    assert_eq!(before_adopt.aggregate_version, 2);
    assert_eq!(before_adopt.metadata_version, 1);

    let request = adoption_request(
        preview.proposal_id.clone(),
        &base,
        preview.input_drafts.clone(),
        "adopt-1",
    );
    let adopted = adopt_proposal(&mut uow, &request, 3_000)?;
    assert!(!adopted.unchanged);
    let revision = adopted.revision.clone().expect("new revision");
    assert_eq!(revision.revision_number, 3);
    assert_eq!(revision.parent_revision_id, Some(base.clone()));
    assert_eq!(
        revision.command_digest,
        Some(preview.command_digest.clone())
    );
    assert_eq!(adopted.consumed_drafts, preview.input_drafts);
    assert_eq!(adopted.proposal.disposition, ProposalDisposition::Adopted);
    assert!(!draft_exists(&mut uow, &draft_a.draft_id)?);
    assert!(draft_exists(&mut uow, &draft_b.draft_id)?);

    let after_adopt = get_project(&mut uow, &project_id())?.expect("project after adopt");
    assert_eq!(after_adopt.head_revision_id, revision.revision_id);
    assert_eq!(after_adopt.aggregate_version, 3);
    assert_eq!(after_adopt.metadata_version, 1);
    let stored = get_proposal(
        &mut uow,
        &workspace_id(),
        &project_id(),
        "test",
        &preview.proposal_id,
    )?
    .expect("stored proposal");
    assert_eq!(stored.disposition, ProposalDisposition::Adopted);

    let retried = adopt_proposal(&mut uow, &request, 3_100)?;
    assert_eq!(retried, adopted);
    assert_eq!(
        get_project(&mut uow, &project_id())?
            .expect("project after retry")
            .aggregate_version,
        3
    );

    let mut conflicting = request.clone();
    conflicting.expected_base_revision_id = revision.revision_id;
    let error = adopt_proposal(&mut uow, &conflicting, 3_200)
        .expect_err("same idempotency key with different parameters must conflict");
    assert_eq!(error.code, ErrorCode::IdempotencyConflict);
    Ok(())
}

#[test]
fn no_semantic_change_is_adopted_unchanged_without_a_new_revision() -> CoreResult<()> {
    let dir = TestDir::new("proposal-unchanged").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let base = setup_project(&mut uow, 1_000)?;
    let draft = save_draft_receipt(
        &mut uow,
        &base,
        DraftKind::Script,
        DraftTarget::Scene {
            scene_id: scene_id(),
        },
        json!({"script": "Same"}),
        "test",
        "draft-same",
        1_100,
    )?;
    let preview = preview_change(
        &mut uow,
        &preview_request(
            &base,
            vec![DraftTarget::Scene {
                scene_id: scene_id(),
            }],
            vec![draft.draft_id.clone()],
            text_command("Hello"),
            "test",
        ),
        2_000,
    )?;
    let adopted = adopt_proposal(
        &mut uow,
        &adoption_request(
            preview.proposal_id.clone(),
            &base,
            preview.input_drafts.clone(),
            "adopt-same",
        ),
        3_000,
    )?;
    assert!(adopted.unchanged);
    assert!(adopted.revision.is_none());
    assert!(adopted.changed_objects.is_empty());
    assert_eq!(adopted.proposal.disposition, ProposalDisposition::Adopted);
    assert!(adopted.proposal.adopted_unchanged);
    assert!(!draft_exists(&mut uow, &draft.draft_id)?);
    let project = get_project(&mut uow, &project_id())?.expect("project");
    assert_eq!(project.head_revision_id, base);
    assert_eq!(project.aggregate_version, 2);
    assert_eq!(project.metadata_version, 1);
    Ok(())
}

#[test]
fn adoption_rejects_a_changed_head_or_changed_input_draft() -> CoreResult<()> {
    let dir = TestDir::new("proposal-stale").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let base = setup_project(&mut uow, 1_000)?;
    let draft = save_draft_receipt(
        &mut uow,
        &base,
        DraftKind::Script,
        DraftTarget::Scene {
            scene_id: scene_id(),
        },
        json!({"script": "v1"}),
        "test",
        "draft-stale",
        1_100,
    )?;
    let stale_head_preview = preview_change(
        &mut uow,
        &preview_request(
            &base,
            vec![DraftTarget::Scene {
                scene_id: scene_id(),
            }],
            vec![draft.draft_id.clone()],
            text_command("head change"),
            "test",
        ),
        2_000,
    )?;
    let new_head = set_canvas(&mut uow, base.clone(), "head-change", 2_100)?;
    let error = adopt_proposal(
        &mut uow,
        &adoption_request(
            stale_head_preview.proposal_id,
            &base,
            stale_head_preview.input_drafts,
            "adopt-stale-head",
        ),
        2_200,
    )
    .expect_err("a changed head must make the proposal stale");
    assert_eq!(error.code, ErrorCode::StaleProposal);
    assert!(draft_exists(&mut uow, &draft.draft_id)?);

    let draft_preview = preview_change(
        &mut uow,
        &preview_request(
            &new_head,
            vec![DraftTarget::Scene {
                scene_id: scene_id(),
            }],
            vec![draft.draft_id.clone()],
            text_command("draft change"),
            "test",
        ),
        2_300,
    )?;
    let updated_draft = save_draft(
        &mut uow,
        &SaveDraftRequest {
            workspace_id: workspace_id(),
            project_id: project_id(),
            actor_id: "test".to_owned(),
            kind: DraftKind::Script,
            target: DraftTarget::Scene {
                scene_id: scene_id(),
            },
            base_revision_id: new_head.clone(),
            expected_seq: 1,
            payload: json!({"script": "v2"}),
            asset_refs: Vec::new(),
            request_key: "draft-stale-update".to_owned(),
        },
        2_400,
    )?;
    assert_eq!(updated_draft.draft_seq, 2);
    let error = adopt_proposal(
        &mut uow,
        &adoption_request(
            draft_preview.proposal_id,
            &new_head,
            draft_preview.input_drafts,
            "adopt-stale-draft",
        ),
        2_500,
    )
    .expect_err("a changed input draft must make the proposal stale");
    assert_eq!(error.code, ErrorCode::StaleProposal);
    let project = get_project(&mut uow, &project_id())?.expect("project");
    assert_eq!(project.head_revision_id, new_head);
    assert!(draft_exists(&mut uow, &draft.draft_id)?);
    Ok(())
}

#[test]
fn a_locked_target_preview_warns_and_adoption_returns_target_locked() -> CoreResult<()> {
    let dir = TestDir::new("proposal-locked").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let base = setup_project(&mut uow, 1_000)?;
    let locked_head = add_text_lock(&mut uow, base, 1_100)?;
    let draft = save_draft_receipt(
        &mut uow,
        &locked_head,
        DraftKind::Script,
        DraftTarget::Scene {
            scene_id: scene_id(),
        },
        json!({"script": "locked"}),
        "test",
        "draft-locked",
        1_200,
    )?;
    let preview = preview_change(
        &mut uow,
        &preview_request(
            &locked_head,
            vec![DraftTarget::Scene {
                scene_id: scene_id(),
            }],
            vec![draft.draft_id.clone()],
            text_command("blocked"),
            "test",
        ),
        2_000,
    )?;
    assert!(preview
        .warnings
        .iter()
        .any(|warning| warning == "target_locked"));
    assert!(preview
        .changed_objects
        .iter()
        .any(|changed| changed.kind == "text"));
    let error = adopt_proposal(
        &mut uow,
        &adoption_request(
            preview.proposal_id.clone(),
            &locked_head,
            preview.input_drafts,
            "adopt-locked",
        ),
        2_100,
    )
    .expect_err("a locked target must reject adoption");
    assert_eq!(error.code, ErrorCode::TargetLocked);
    let project = get_project(&mut uow, &project_id())?.expect("project");
    assert_eq!(project.head_revision_id, locked_head);
    assert!(draft_exists(&mut uow, &draft.draft_id)?);
    let stored = get_proposal(
        &mut uow,
        &workspace_id(),
        &project_id(),
        "test",
        &preview.proposal_id,
    )?
    .expect("locked proposal");
    assert_eq!(stored.disposition, ProposalDisposition::Pending);
    Ok(())
}

#[test]
fn dismiss_supersede_and_match_only_the_selected_draft() -> CoreResult<()> {
    let dir = TestDir::new("proposal-disposition").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let base = setup_project(&mut uow, 1_000)?;
    let draft_a = save_draft_receipt(
        &mut uow,
        &base,
        DraftKind::Script,
        DraftTarget::Scene {
            scene_id: scene_id(),
        },
        json!({"script": "A"}),
        "test",
        "draft-a",
        1_100,
    )?;
    let draft_b = save_draft_receipt(
        &mut uow,
        &base,
        DraftKind::Storyboard,
        DraftTarget::ProjectRoot,
        json!({"cards": []}),
        "test",
        "draft-b",
        1_200,
    )?;
    let p1 = preview_change(
        &mut uow,
        &preview_request(
            &base,
            vec![DraftTarget::Scene {
                scene_id: scene_id(),
            }],
            vec![draft_a.draft_id.clone()],
            text_command("candidate 1"),
            "test",
        ),
        2_000,
    )?;
    let p2 = preview_change(
        &mut uow,
        &preview_request(
            &base,
            vec![DraftTarget::Scene {
                scene_id: scene_id(),
            }],
            vec![draft_a.draft_id.clone()],
            text_command("candidate 2"),
            "test",
        ),
        2_100,
    )?;
    let p3 = preview_change(
        &mut uow,
        &preview_request(
            &base,
            vec![DraftTarget::Scene {
                scene_id: scene_id(),
            }],
            vec![draft_a.draft_id.clone()],
            text_command("candidate 3"),
            "test",
        ),
        2_200,
    )?;
    let dismissed = dismiss_proposal(
        &mut uow,
        &DismissProposalRequest {
            workspace_id: workspace_id(),
            project_id: project_id(),
            actor_id: "test".to_owned(),
            proposal_id: p1.proposal_id.clone(),
        },
        2_300,
    )?;
    assert_eq!(dismissed.disposition, ProposalDisposition::Dismissed);
    assert!(draft_exists(&mut uow, &draft_a.draft_id)?);

    let adopted = adopt_proposal(
        &mut uow,
        &adoption_request(p2.proposal_id.clone(), &base, p2.input_drafts, "adopt-p2"),
        2_400,
    )?;
    assert_eq!(adopted.proposal.disposition, ProposalDisposition::Adopted);
    assert!(!draft_exists(&mut uow, &draft_a.draft_id)?);
    assert!(draft_exists(&mut uow, &draft_b.draft_id)?);
    let superseded = get_proposal(
        &mut uow,
        &workspace_id(),
        &project_id(),
        "test",
        &p3.proposal_id,
    )?
    .expect("superseded proposal");
    assert_eq!(superseded.disposition, ProposalDisposition::Superseded);
    let still_dismissed = get_proposal(
        &mut uow,
        &workspace_id(),
        &project_id(),
        "test",
        &p1.proposal_id,
    )?
    .expect("dismissed proposal");
    assert_eq!(still_dismissed.disposition, ProposalDisposition::Dismissed);

    let new_head = adopted.revision.expect("revision").revision_id;
    let p4 = preview_change(
        &mut uow,
        &preview_request(
            &new_head,
            vec![DraftTarget::ProjectRoot],
            vec![draft_b.draft_id.clone()],
            vec![CompositionCommand::SetCanvas {
                width: 1280,
                height: 720,
                background: Color::opaque(0, 0, 0),
            }],
            "test",
        ),
        2_500,
    )?;
    let dismissed_b = dismiss_proposal(
        &mut uow,
        &DismissProposalRequest {
            workspace_id: workspace_id(),
            project_id: project_id(),
            actor_id: "test".to_owned(),
            proposal_id: p4.proposal_id,
        },
        2_600,
    )?;
    assert_eq!(dismissed_b.disposition, ProposalDisposition::Dismissed);
    assert!(draft_exists(&mut uow, &draft_b.draft_id)?);
    Ok(())
}

#[test]
fn adoption_transaction_rolls_back_and_same_key_retry_succeeds() -> CoreResult<()> {
    let dir = TestDir::new("proposal-rollback").expect("temp dir");
    let database = dir.database();
    let mut uow = SqliteUnitOfWork::open(&database)?;
    let base = setup_project(&mut uow, 1_000)?;
    let draft = save_draft_receipt(
        &mut uow,
        &base,
        DraftKind::Script,
        DraftTarget::Scene {
            scene_id: scene_id(),
        },
        json!({"script": "rollback"}),
        "test",
        "draft-rollback",
        1_100,
    )?;
    let preview = preview_change(
        &mut uow,
        &preview_request(
            &base,
            vec![DraftTarget::Scene {
                scene_id: scene_id(),
            }],
            vec![draft.draft_id.clone()],
            text_command("atomic"),
            "test",
        ),
        2_000,
    )?;
    let connection = Connection::open(&database).expect("raw sqlite");
    connection
        .execute_batch(
            "CREATE TRIGGER inject_proposal_update_failure
             BEFORE UPDATE ON project_proposals
             WHEN NEW.disposition = 'adopted'
             BEGIN SELECT RAISE(ABORT, 'injected proposal adoption failure'); END;",
        )
        .expect("create proposal trigger");
    drop(connection);
    let request = adoption_request(
        preview.proposal_id.clone(),
        &base,
        preview.input_drafts.clone(),
        "adopt-atomic",
    );
    let error = adopt_proposal(&mut uow, &request, 2_100)
        .expect_err("injected proposal update failure must surface");
    assert_eq!(error.code, ErrorCode::Database);
    let project = get_project(&mut uow, &project_id())?.expect("project before retry");
    assert_eq!(project.head_revision_id, base);
    assert_eq!(project.aggregate_version, 2);
    assert!(draft_exists(&mut uow, &draft.draft_id)?);
    let stored = get_proposal(
        &mut uow,
        &workspace_id(),
        &project_id(),
        "test",
        &preview.proposal_id,
    )?
    .expect("proposal before retry");
    assert_eq!(stored.disposition, ProposalDisposition::Pending);
    let connection = Connection::open(&database).expect("raw sqlite");
    let adoptions: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM project_proposal_adoptions WHERE idempotency_key = 'adopt-atomic'",
            [],
            |row| row.get(0),
        )
        .expect("count adoptions");
    assert_eq!(adoptions, 0);
    connection
        .execute_batch("DROP TRIGGER inject_proposal_update_failure;")
        .expect("drop proposal trigger");
    drop(connection);

    let adopted = adopt_proposal(&mut uow, &request, 2_200)?;
    assert_eq!(adopted.proposal.disposition, ProposalDisposition::Adopted);
    assert!(!draft_exists(&mut uow, &draft.draft_id)?);
    let project = get_project(&mut uow, &project_id())?.expect("project after retry");
    assert_eq!(project.aggregate_version, 3);
    Ok(())
}

#[test]
fn proposal_boundaries_and_archived_project_are_rechecked() -> CoreResult<()> {
    let dir = TestDir::new("proposal-permissions").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let base = setup_project(&mut uow, 1_000)?;
    let other_draft = save_draft_receipt(
        &mut uow,
        &base,
        DraftKind::Brief,
        DraftTarget::ProjectRoot,
        json!({"text": "private"}),
        "other",
        "draft-other",
        1_100,
    )?;
    let error = preview_change(
        &mut uow,
        &preview_request(
            &base,
            vec![DraftTarget::ProjectRoot],
            vec![other_draft.draft_id],
            vec![CompositionCommand::SetCanvas {
                width: 1280,
                height: 720,
                background: Color::opaque(0, 0, 0),
            }],
            "test",
        ),
        2_000,
    )
    .expect_err("another actor's draft must not be bound");
    assert_eq!(error.code, ErrorCode::AuthorizationRequired);

    let missing_target = preview_change(
        &mut uow,
        &preview_request(
            &base,
            vec![DraftTarget::Scene {
                scene_id: SceneId::new("missing-scene")?,
            }],
            Vec::new(),
            text_command("missing"),
            "test",
        ),
        2_100,
    )
    .expect_err("a target missing from the base revision must be rejected");
    assert_eq!(missing_target.code, ErrorCode::TargetMissing);
    let out_of_scope = preview_change(
        &mut uow,
        &preview_request(
            &base,
            vec![DraftTarget::Scene {
                scene_id: scene_id(),
            }],
            Vec::new(),
            vec![CompositionCommand::SetCanvas {
                width: 1280,
                height: 720,
                background: Color::opaque(0, 0, 0),
            }],
            "test",
        ),
        2_050,
    )
    .expect_err("commands outside the proposal targets must be rejected");
    assert_eq!(out_of_scope.code, ErrorCode::ValidationFailed);
    assert!(list_proposals(&mut uow, &workspace_id(), &project_id(), "test", None)?.is_empty());

    let draft = save_draft_receipt(
        &mut uow,
        &base,
        DraftKind::Script,
        DraftTarget::Scene {
            scene_id: scene_id(),
        },
        json!({"script": "permission"}),
        "test",
        "draft-permission",
        1_200,
    )?;
    let preview = preview_change(
        &mut uow,
        &preview_request(
            &base,
            vec![DraftTarget::Scene {
                scene_id: scene_id(),
            }],
            vec![draft.draft_id.clone()],
            text_command("archived"),
            "test",
        ),
        2_200,
    )?;
    let archived = set_project_state(
        &mut uow,
        &SetProjectStateRequest {
            project_id: project_id(),
            expected_metadata_version: 1,
            target_state: ProjectState::Archived,
            actor: "test".to_owned(),
        },
        2_300,
    )?;
    assert_eq!(archived.state, ProjectState::Archived);
    let error = adopt_proposal(
        &mut uow,
        &adoption_request(
            preview.proposal_id,
            &base,
            preview.input_drafts,
            "adopt-archived",
        ),
        2_400,
    )
    .expect_err("archived projects are read-only");
    assert_eq!(error.code, ErrorCode::ProjectReadOnly);
    assert!(draft_exists(&mut uow, &draft.draft_id)?);
    assert!(get_editing_draft(
        &mut uow,
        &workspace_id(),
        &project_id(),
        "test",
        DraftKind::Script,
        &DraftTarget::Scene {
            scene_id: scene_id(),
        }
    )?
    .is_some());
    Ok(())
}

#[test]
fn v096_t02_adoption_receipt_loss_after_restart_replays_once_and_keeps_unconsumed_draft(
) -> CoreResult<()> {
    let dir = TestDir::new("proposal-receipt-loss").expect("temp dir");
    let database = dir.database();
    let mut uow = SqliteUnitOfWork::open(&database)?;
    let base = setup_project(&mut uow, 1_000)?;
    let consumed = save_draft_receipt(
        &mut uow,
        &base,
        DraftKind::Script,
        DraftTarget::Scene {
            scene_id: scene_id(),
        },
        json!({"script": "consumed"}),
        "test",
        "v096-t02-draft-a",
        1_100,
    )?;
    let kept = save_draft_receipt(
        &mut uow,
        &base,
        DraftKind::Storyboard,
        DraftTarget::ProjectRoot,
        json!({"cards": []}),
        "test",
        "v096-t02-draft-b",
        1_200,
    )?;
    let preview = preview_change(
        &mut uow,
        &preview_request(
            &base,
            vec![DraftTarget::Scene {
                scene_id: scene_id(),
            }],
            vec![consumed.draft_id.clone()],
            text_command("adopted once"),
            "test",
        ),
        2_000,
    )?;
    let request = adoption_request(
        preview.proposal_id.clone(),
        &base,
        preview.input_drafts.clone(),
        "v096-t02-adopt",
    );

    adopt_proposal(&mut uow, &request, 3_000)?;
    drop(uow);

    let mut uow = SqliteUnitOfWork::open(&database)?;
    let committed = get_project(&mut uow, &project_id())?.expect("project after commit");
    assert_eq!(committed.head_revision_number, 3);
    assert_eq!(committed.aggregate_version, 3);
    assert!(!draft_exists(&mut uow, &consumed.draft_id)?);
    assert!(draft_exists(&mut uow, &kept.draft_id)?);

    let retried = adopt_proposal(&mut uow, &request, 3_100)?;
    assert!(!retried.unchanged);
    let revision = retried.revision.clone().expect("replayed revision");
    assert_eq!(revision.revision_number, 3);
    assert_eq!(
        revision.revision_id, committed.head_revision_id,
        "receipt replay must return the already committed revision"
    );
    assert_eq!(retried.proposal.disposition, ProposalDisposition::Adopted);
    assert_eq!(retried.consumed_drafts, preview.input_drafts);

    let after = get_project(&mut uow, &project_id())?.expect("project after replay");
    assert_eq!(after.head_revision_id, committed.head_revision_id);
    assert_eq!(after.head_revision_number, 3);
    assert_eq!(after.aggregate_version, 3);
    assert!(!draft_exists(&mut uow, &consumed.draft_id)?);
    let kept_draft = get_editing_draft(
        &mut uow,
        &workspace_id(),
        &project_id(),
        "test",
        DraftKind::Storyboard,
        &DraftTarget::ProjectRoot,
    )?
    .expect("unconsumed draft remains retrievable");
    assert_eq!(kept_draft.draft_id, kept.draft_id);
    assert_eq!(kept_draft.payload, json!({"cards": []}));
    Ok(())
}
