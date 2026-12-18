use autov_contracts::composition::{Color, PlacementMode};
use autov_contracts::content::{Asset, AssetKind, AssetRef, ContentHash, RightsRecord};
use autov_contracts::draft::{DraftKind, DraftTarget, SaveDraftRequest, MAX_DRAFT_PAYLOAD_BYTES};
use autov_contracts::error::{CoreResult, ErrorCode};
use autov_contracts::ids::{AssetId, ProjectId, RevisionId, SceneId, ScriptSegmentId, WorkspaceId};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, ProjectState,
    SetProjectStateRequest, VideoGoalSpec,
};
use autov_contracts::time::RationalTime;
use autov_core::draft::{
    get_editing_draft, list_editing_drafts, list_project_draft_summaries, save_draft,
};
use autov_core::project::{apply_commands, create_project, get_project, set_project_state};
use autov_core::transaction::within_transaction;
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
        name: "Draft contract".to_owned(),
        goal: VideoGoalSpec::new("Draft contract"),
        initial_composition: None,
        actor: "test".to_owned(),
    }
}

fn add_scene(
    uow: &mut SqliteUnitOfWork,
    project_id: &ProjectId,
    base_revision_id: RevisionId,
    now_ms: i64,
) -> CoreResult<RevisionId> {
    let result = apply_commands(
        uow,
        &ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id,
            idempotency_key: "draft-contract-scene".to_owned(),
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
        now_ms,
    )?;
    Ok(result.revision_id)
}

fn set_canvas(
    uow: &mut SqliteUnitOfWork,
    project_id: &ProjectId,
    base_revision_id: RevisionId,
    now_ms: i64,
) -> CoreResult<RevisionId> {
    let result = apply_commands(
        uow,
        &ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id,
            idempotency_key: "draft-contract-canvas".to_owned(),
            commands: vec![CompositionCommand::SetCanvas {
                width: 1280,
                height: 720,
                background: Color::opaque(1, 2, 3),
            }],
            actor: "test".to_owned(),
        },
        now_ms,
    )?;
    Ok(result.revision_id)
}

fn insert_asset(uow: &mut SqliteUnitOfWork) -> CoreResult<AssetRef> {
    let asset_id = AssetId::new("draft-asset")?;
    let content_hash = ContentHash::from_bytes(b"draft-asset");
    within_transaction(uow, |repositories| {
        repositories.content().insert_asset(&Asset {
            asset_id: asset_id.clone(),
            content_hash: content_hash.clone(),
            media_type: "image/png".to_owned(),
            byte_len: 4,
            original_name: Some("draft-asset.png".to_owned()),
            rights: RightsRecord::default(),
            created_at_ms: 1,
            kind: AssetKind::SourceAsset,
        })
    })?;
    Ok(AssetRef {
        asset_id,
        content_hash,
    })
}

#[allow(clippy::too_many_arguments)]
fn save_request(
    project_id: &ProjectId,
    base_revision_id: &RevisionId,
    kind: DraftKind,
    target: DraftTarget,
    expected_seq: u64,
    payload: Value,
    asset_refs: Vec<AssetRef>,
    request_key: &str,
) -> SaveDraftRequest {
    SaveDraftRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        actor_id: "test".to_owned(),
        kind,
        target,
        base_revision_id: base_revision_id.clone(),
        expected_seq,
        payload,
        asset_refs,
        request_key: request_key.to_owned(),
    }
}

#[test]
fn drafts_survive_restart_and_are_isolated_by_project() -> CoreResult<()> {
    let dir = TestDir::new("draft-durable").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_a = project_id_for("draft-project-a");
    let created_a = create_project(&mut uow, &create_request(project_a.clone()), 1_000)?;
    let revision_a = add_scene(
        &mut uow,
        &project_a,
        created_a.initial_revision.revision_id.clone(),
        1_100,
    )?;
    let asset_ref = insert_asset(&mut uow)?;

    let project_b = project_id_for("draft-project-b");
    let created_b = create_project(&mut uow, &create_request(project_b.clone()), 1_200)?;

    let brief_payload = json!({
        "text": "你好，映序 🎬",
        "notes": null
    });
    let brief_receipt = save_draft(
        &mut uow,
        &save_request(
            &project_a,
            &revision_a,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            0,
            brief_payload.clone(),
            vec![asset_ref.clone()],
            "brief-a",
        ),
        2_000,
    )?;
    assert_eq!(brief_receipt.draft_seq, 1);
    assert!(!brief_receipt.stale);

    let script_receipt = save_draft(
        &mut uow,
        &save_request(
            &project_a,
            &revision_a,
            DraftKind::Script,
            DraftTarget::ScriptSegment {
                segment_id: ScriptSegmentId::new("segment-1")?,
            },
            0,
            json!({"script": "第一幕", "segments": []}),
            Vec::new(),
            "script-a",
        ),
        2_100,
    )?;
    assert_eq!(script_receipt.draft_seq, 1);

    let parameter_receipt = save_draft(
        &mut uow,
        &save_request(
            &project_a,
            &revision_a,
            DraftKind::Parameters,
            DraftTarget::ProjectRoot,
            0,
            json!({"values": {"speed": null}}),
            Vec::new(),
            "parameters-a",
        ),
        2_200,
    )?;
    assert_eq!(parameter_receipt.draft_seq, 1);

    let storyboard_receipt = save_draft(
        &mut uow,
        &save_request(
            &project_a,
            &revision_a,
            DraftKind::Storyboard,
            DraftTarget::Scene {
                scene_id: scene_id(),
            },
            0,
            json!({"cards": []}),
            Vec::new(),
            "story-a",
        ),
        2_300,
    )?;
    assert_eq!(storyboard_receipt.draft_seq, 1);

    let b_receipt = save_draft(
        &mut uow,
        &save_request(
            &project_b,
            &created_b.initial_revision.revision_id,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            0,
            json!({"text": "B 项目"}),
            Vec::new(),
            "story-a",
        ),
        3_000,
    )?;
    assert_eq!(b_receipt.draft_seq, 1);

    let drafts_a = list_editing_drafts(&mut uow, &workspace_id(), &project_a, "test")?;
    assert_eq!(drafts_a.len(), 4);
    assert!(get_editing_draft(
        &mut uow,
        &workspace_id(),
        &project_b,
        "test",
        DraftKind::Storyboard,
        &DraftTarget::ProjectRoot
    )?
    .is_none());

    let summaries = list_project_draft_summaries(&mut uow, &workspace_id(), "test")?;
    let summary_a = summaries
        .iter()
        .find(|summary| summary.project_id == project_a)
        .expect("project A draft summary");
    assert_eq!(summary_a.draft_count, 4);
    assert_eq!(summary_a.latest_kind, DraftKind::Storyboard);
    assert_eq!(
        summary_a.latest_target,
        DraftTarget::Scene {
            scene_id: scene_id()
        }
    );
    assert_eq!(summary_a.latest_base_revision_id, revision_a);
    assert_eq!(summary_a.latest_updated_at_ms, 2_300);
    let summary_b = summaries
        .iter()
        .find(|summary| summary.project_id == project_b)
        .expect("project B draft summary");
    assert_eq!(summary_b.draft_count, 1);

    let project = get_project(&mut uow, &project_a)?.expect("project A");
    assert_eq!(project.aggregate_version, 2);
    assert_eq!(project.metadata_version, 1);

    drop(uow);
    let mut reopened = SqliteUnitOfWork::open(dir.database())?;
    let recovered = get_editing_draft(
        &mut reopened,
        &workspace_id(),
        &project_a,
        "test",
        DraftKind::Brief,
        &DraftTarget::ProjectRoot,
    )?
    .expect("recovered draft");
    assert_eq!(recovered.draft_id, brief_receipt.draft_id);
    assert_eq!(recovered.payload, brief_payload);
    assert_eq!(recovered.asset_refs, vec![asset_ref]);
    assert_eq!(recovered.draft_seq, 1);
    assert_eq!(recovered.base_revision_id, revision_a);
    assert_eq!(
        list_editing_drafts(&mut reopened, &workspace_id(), &project_a, "test")?.len(),
        4
    );
    assert_eq!(
        list_project_draft_summaries(&mut reopened, &workspace_id(), "test")?
            .iter()
            .find(|summary| summary.project_id == project_a)
            .expect("summary after restart")
            .latest_target,
        DraftTarget::Scene {
            scene_id: scene_id()
        }
    );
    Ok(())
}

#[test]
fn draft_sequence_cas_idempotency_and_late_receipts_do_not_overwrite() -> CoreResult<()> {
    let dir = TestDir::new("draft-cas").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = project_id_for("draft-project-cas");
    let created = create_project(&mut uow, &create_request(project_id.clone()), 1_000)?;
    let base_revision = created.initial_revision.revision_id;

    let first_request = save_request(
        &project_id,
        &base_revision,
        DraftKind::Brief,
        DraftTarget::ProjectRoot,
        0,
        json!({"text": "v1"}),
        Vec::new(),
        "k1",
    );
    let first = save_draft(&mut uow, &first_request, 1_100)?;
    assert_eq!(first.draft_seq, 1);
    assert_eq!(save_draft(&mut uow, &first_request, 1_150)?, first);

    let mut different_payload = first_request.clone();
    different_payload.payload = json!({"text": "different"});
    let error = save_draft(&mut uow, &different_payload, 1_160)
        .expect_err("same request key with different content must conflict");
    assert_eq!(error.code, ErrorCode::IdempotencyConflict);

    let second = save_draft(
        &mut uow,
        &save_request(
            &project_id,
            &base_revision,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            1,
            json!({"text": "v2"}),
            Vec::new(),
            "k2",
        ),
        1_200,
    )?;
    assert_eq!(second.draft_seq, 2);

    let third = save_draft(
        &mut uow,
        &save_request(
            &project_id,
            &base_revision,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            2,
            json!({"text": "v3"}),
            Vec::new(),
            "k3",
        ),
        1_300,
    )?;
    assert_eq!(third.draft_seq, 3);

    assert_eq!(save_draft(&mut uow, &first_request, 1_350)?, first);
    let current = get_editing_draft(
        &mut uow,
        &workspace_id(),
        &project_id,
        "test",
        DraftKind::Brief,
        &DraftTarget::ProjectRoot,
    )?
    .expect("current draft");
    assert_eq!(current.draft_seq, 3);
    assert_eq!(current.payload, json!({"text": "v3"}));

    let fourth = save_draft(
        &mut uow,
        &save_request(
            &project_id,
            &base_revision,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            3,
            json!({"text": "v4"}),
            Vec::new(),
            "k4",
        ),
        1_400,
    )?;
    assert_eq!(fourth.draft_seq, 4);
    let error = save_draft(
        &mut uow,
        &save_request(
            &project_id,
            &base_revision,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            3,
            json!({"text": "v5"}),
            Vec::new(),
            "k5",
        ),
        1_450,
    )
    .expect_err("the second writer at the same sequence must conflict");
    assert_eq!(error.code, ErrorCode::DraftConflict);
    let current = get_editing_draft(
        &mut uow,
        &workspace_id(),
        &project_id,
        "test",
        DraftKind::Brief,
        &DraftTarget::ProjectRoot,
    )?
    .expect("current draft");
    assert_eq!(current.draft_seq, 4);
    assert_eq!(current.payload, json!({"text": "v4"}));

    set_canvas(&mut uow, &project_id, base_revision.clone(), 1_500)?;
    let stale = save_draft(
        &mut uow,
        &save_request(
            &project_id,
            &base_revision,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            4,
            json!({"text": "v6"}),
            Vec::new(),
            "k6",
        ),
        1_600,
    )?;
    assert_eq!(stale.draft_seq, 5);
    assert!(
        stale.stale,
        "a changed head must mark the saved draft stale"
    );

    assert_eq!(save_draft(&mut uow, &first_request, 1_700)?, first);
    let current = get_editing_draft(
        &mut uow,
        &workspace_id(),
        &project_id,
        "test",
        DraftKind::Brief,
        &DraftTarget::ProjectRoot,
    )?
    .expect("current draft");
    assert_eq!(current.draft_seq, 5);
    assert_eq!(current.payload, json!({"text": "v6"}));
    let project = get_project(&mut uow, &project_id)?.expect("project");
    assert_eq!(project.aggregate_version, 2);
    assert_eq!(project.metadata_version, 1);
    Ok(())
}

#[test]
fn invalid_payloads_targets_assets_and_archived_projects_are_rejected() -> CoreResult<()> {
    let dir = TestDir::new("draft-validation").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(dir.database())?;
    let project_id = project_id_for("draft-project-validation");
    let other_project = project_id_for("draft-project-other");
    let created = create_project(&mut uow, &create_request(project_id.clone()), 1_000)?;
    let other = create_project(&mut uow, &create_request(other_project), 1_050)?;
    let base = created.initial_revision.revision_id;

    let credential_value = format!("{} {}", "Bearer", "abcdefghijklmnopqrstuvwxyz");
    let invalid_payloads = vec![
        json!("not an object"),
        json!({"text": "x".repeat(MAX_DRAFT_PAYLOAD_BYTES)}),
        json!({"api_key": "value"}),
        json!({"text": r"C:\secret\file.png"}),
        json!({"text": "<script>alert(1)</script>"}),
        json!({"text": credential_value}),
    ];
    for (index, payload) in invalid_payloads.into_iter().enumerate() {
        let request = save_request(
            &project_id,
            &base,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            0,
            payload,
            Vec::new(),
            &format!("invalid-{index}"),
        );
        let error = save_draft(&mut uow, &request, 1_100)
            .expect_err("unsafe draft payload must be rejected");
        assert_eq!(error.code, ErrorCode::ValidationFailed);
    }

    let invalid_key = save_request(
        &project_id,
        &base,
        DraftKind::Brief,
        DraftTarget::ProjectRoot,
        0,
        json!({"text": "valid"}),
        Vec::new(),
        "bad key",
    );
    let error = save_draft(&mut uow, &invalid_key, 1_150)
        .expect_err("invalid request key must be rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let missing_target = save_request(
        &project_id,
        &base,
        DraftKind::Storyboard,
        DraftTarget::Scene {
            scene_id: SceneId::new("missing-scene")?,
        },
        0,
        json!({"cards": []}),
        Vec::new(),
        "missing-target",
    );
    let error = save_draft(&mut uow, &missing_target, 1_200)
        .expect_err("a target missing from the base revision must be rejected");
    assert_eq!(error.code, ErrorCode::TargetMissing);

    let wrong_base = save_request(
        &project_id,
        &other.initial_revision.revision_id,
        DraftKind::Brief,
        DraftTarget::ProjectRoot,
        0,
        json!({"text": "wrong project"}),
        Vec::new(),
        "wrong-base",
    );
    let error = save_draft(&mut uow, &wrong_base, 1_250)
        .expect_err("a revision from another project must be rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let missing_asset = save_request(
        &project_id,
        &base,
        DraftKind::Brief,
        DraftTarget::ProjectRoot,
        0,
        json!({"text": "missing asset"}),
        vec![AssetRef {
            asset_id: AssetId::new("missing-asset")?,
            content_hash: ContentHash::from_bytes(b"missing"),
        }],
        "missing-asset",
    );
    let error = save_draft(&mut uow, &missing_asset, 1_300)
        .expect_err("a missing asset reference must be rejected");
    assert_eq!(error.code, ErrorCode::MissingInput);

    assert!(list_editing_drafts(&mut uow, &workspace_id(), &project_id, "test")?.is_empty());

    let archived = set_project_state(
        &mut uow,
        &SetProjectStateRequest {
            project_id: project_id.clone(),
            expected_metadata_version: 1,
            target_state: ProjectState::Archived,
            actor: "test".to_owned(),
        },
        1_350,
    )?;
    assert_eq!(archived.state, ProjectState::Archived);
    let error = save_draft(
        &mut uow,
        &save_request(
            &project_id,
            &base,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            0,
            json!({"text": "archived"}),
            Vec::new(),
            "archived",
        ),
        1_400,
    )
    .expect_err("archived projects are read-only");
    assert_eq!(error.code, ErrorCode::ProjectReadOnly);
    Ok(())
}

#[test]
fn storage_failure_rolls_back_draft_and_request_records() -> CoreResult<()> {
    let dir = TestDir::new("draft-failure").expect("temp dir");
    let database = dir.database();
    let mut uow = SqliteUnitOfWork::open(&database)?;
    let project_id = project_id_for("draft-project-failure");
    let created = create_project(&mut uow, &create_request(project_id.clone()), 1_000)?;
    let base = created.initial_revision.revision_id;
    save_draft(
        &mut uow,
        &save_request(
            &project_id,
            &base,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            0,
            json!({"text": "old"}),
            Vec::new(),
            "k1",
        ),
        1_100,
    )?;

    let connection = Connection::open(&database).expect("raw sqlite");
    connection
        .execute_batch(
            "CREATE TRIGGER inject_draft_update_failure
             BEFORE UPDATE ON project_editing_drafts
             BEGIN SELECT RAISE(ABORT, 'injected draft update failure'); END;",
        )
        .expect("create draft trigger");
    drop(connection);
    let error = save_draft(
        &mut uow,
        &save_request(
            &project_id,
            &base,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            1,
            json!({"text": "new"}),
            Vec::new(),
            "k2",
        ),
        1_200,
    )
    .expect_err("injected draft update failure must surface");
    assert_eq!(error.code, ErrorCode::Database);
    let current = get_editing_draft(
        &mut uow,
        &workspace_id(),
        &project_id,
        "test",
        DraftKind::Brief,
        &DraftTarget::ProjectRoot,
    )?
    .expect("old draft");
    assert_eq!(current.draft_seq, 1);
    assert_eq!(current.payload, json!({"text": "old"}));
    let connection = Connection::open(&database).expect("raw sqlite");
    connection
        .execute_batch("DROP TRIGGER inject_draft_update_failure;")
        .expect("drop draft trigger");
    drop(connection);

    let connection = Connection::open(&database).expect("raw sqlite");
    connection
        .execute_batch(
            "CREATE TRIGGER inject_draft_request_failure
             BEFORE INSERT ON project_draft_requests
             BEGIN SELECT RAISE(ABORT, 'injected draft request failure'); END;",
        )
        .expect("create request trigger");
    drop(connection);
    let error = save_draft(
        &mut uow,
        &save_request(
            &project_id,
            &base,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            1,
            json!({"text": "new"}),
            Vec::new(),
            "k2",
        ),
        1_250,
    )
    .expect_err("injected request failure must surface");
    assert_eq!(error.code, ErrorCode::Database);
    let current = get_editing_draft(
        &mut uow,
        &workspace_id(),
        &project_id,
        "test",
        DraftKind::Brief,
        &DraftTarget::ProjectRoot,
    )?
    .expect("old draft");
    assert_eq!(current.draft_seq, 1);
    assert_eq!(current.payload, json!({"text": "old"}));
    let connection = Connection::open(&database).expect("raw sqlite");
    let failed_requests: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM project_draft_requests WHERE request_key = 'k2'",
            [],
            |row| row.get(0),
        )
        .expect("count failed requests");
    assert_eq!(failed_requests, 0);
    connection
        .execute_batch("DROP TRIGGER inject_draft_request_failure;")
        .expect("drop request trigger");
    drop(connection);

    let receipt = save_draft(
        &mut uow,
        &save_request(
            &project_id,
            &base,
            DraftKind::Brief,
            DraftTarget::ProjectRoot,
            1,
            json!({"text": "new"}),
            Vec::new(),
            "k2",
        ),
        1_300,
    )?;
    assert_eq!(receipt.draft_seq, 2);
    let current = get_editing_draft(
        &mut uow,
        &workspace_id(),
        &project_id,
        "test",
        DraftKind::Brief,
        &DraftTarget::ProjectRoot,
    )?
    .expect("updated draft");
    assert_eq!(current.draft_seq, 2);
    assert_eq!(current.payload, json!({"text": "new"}));
    Ok(())
}
