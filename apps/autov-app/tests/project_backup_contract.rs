use autov_contracts::composition::{ImageLayer, Layer, LayerContent, PlacementMode, Transform};
use autov_contracts::content::{
    Artifact, ArtifactKind, ArtifactRef, Asset, AssetKind, AssetRef, ContentHash, RightsRecord,
};
use autov_contracts::draft::{DraftKind, DraftTarget, SaveDraftRequest};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{
    ArtifactId, AssetId, GrantId, LayerId, ProjectId, SceneId, WorkspaceId,
};
use autov_contracts::policy::{ApprovalGrant, AuthorizationAction, GrantIssuer};
use autov_contracts::ports::{BlobStore, UnitOfWork};
use autov_contracts::project::{
    AdoptPreparedArtifactsRequest, ApplyCommandsRequest, CompositionCommand, CreateProjectRequest,
    NameRevisionRequest, ProjectOriginKind, ProjectState, SetProjectStateRequest, VideoGoalSpec,
};
use autov_contracts::project_backup::{ProjectBackupRequest, RestoreProjectBackupRequest};
use autov_contracts::time::RationalTime;
use autov_core::backup::{create_project_backup, restore_project_backup};
use autov_core::draft::{get_editing_draft, list_editing_drafts, save_draft};
use autov_core::project::{
    adopt_prepared_artifacts, apply_commands, create_project, get_project, list_named_versions,
    name_revision, set_project_state,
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
        std::fs::create_dir_all(path.join(".autov"))?;
        Ok(Self { path })
    }

    fn database(&self) -> PathBuf {
        self.path.join(".autov").join("autov.db")
    }

    fn blob_root(&self) -> PathBuf {
        self.path.join(".autov")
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
    ProjectId::new("backup-project").expect("project id")
}

fn scene_id() -> SceneId {
    SceneId::new("scene-1").expect("scene id")
}

fn layer_id() -> LayerId {
    LayerId::new("image-1").expect("layer id")
}

fn create_request() -> CreateProjectRequest {
    CreateProjectRequest {
        workspace_id: workspace_id(),
        project_id: Some(project_id()),
        name: "Backup project".to_owned(),
        goal: VideoGoalSpec::new("Backup project"),
        initial_composition: None,
        actor: "test".to_owned(),
    }
}

fn seed_blob(
    blobs: &mut FileBlobStore,
    directory: &TestDir,
    name: &str,
    bytes: &[u8],
) -> CoreResult<ContentHash> {
    let path = directory.path.join(name);
    std::fs::write(&path, bytes).map_err(|error| {
        autov_contracts::error::CoreError::new(
            ErrorCode::Io,
            format!("failed to write test blob source: {error}"),
        )
    })?;
    Ok(blobs.put_file(&path)?.content_hash)
}

fn seed_asset(
    uow: &mut SqliteUnitOfWork,
    blobs: &mut FileBlobStore,
    directory: &TestDir,
) -> CoreResult<AssetRef> {
    let asset_id = AssetId::new("backup-asset")?;
    let content_hash = seed_blob(blobs, directory, "backup-asset.bin", b"backup-asset")?;
    let asset = Asset {
        asset_id: asset_id.clone(),
        content_hash: content_hash.clone(),
        media_type: "image/png".to_owned(),
        byte_len: 13,
        original_name: Some("backup-asset.bin".to_owned()),
        rights: RightsRecord::default(),
        created_at_ms: 1,
        kind: AssetKind::SourceAsset,
    };
    uow.transaction(&mut |repositories| repositories.content().insert_asset(&asset))?;
    Ok(AssetRef {
        asset_id,
        content_hash,
    })
}

fn seed_artifact(
    uow: &mut SqliteUnitOfWork,
    blobs: &mut FileBlobStore,
    directory: &TestDir,
) -> CoreResult<ArtifactRef> {
    let artifact_id = ArtifactId::new("backup-artifact")?;
    let content_hash = seed_blob(blobs, directory, "backup-artifact.bin", b"backup-artifact")?;
    let artifact = Artifact {
        artifact_id: artifact_id.clone(),
        content_hash: content_hash.clone(),
        media_type: "application/octet-stream".to_owned(),
        byte_len: 16,
        kind: ArtifactKind::Proxy,
        created_at_ms: 2,
    };
    uow.transaction(&mut |repositories| repositories.content().insert_artifact(&artifact))?;
    Ok(ArtifactRef::new(artifact_id, content_hash))
}

fn image_layer(asset: AssetRef) -> Layer {
    Layer {
        id: layer_id(),
        parent: None,
        transform: Transform::default(),
        opacity: 1.0,
        content: LayerContent::Image(ImageLayer {
            asset,
            width: 320.0,
            height: 180.0,
        }),

        clip_rect: None,

        overlay_role: None,

        overlay_target: None,
    }
}

fn save_request(
    actor: &str,
    kind: DraftKind,
    target: DraftTarget,
    payload: serde_json::Value,
    request_key: &str,
) -> SaveDraftRequest {
    SaveDraftRequest {
        workspace_id: workspace_id(),
        project_id: project_id(),
        actor_id: actor.to_owned(),
        kind,
        target,
        base_revision_id: autov_contracts::ids::RevisionId::new("unused").expect("placeholder"),
        expected_seq: 0,
        payload,
        asset_refs: Vec::new(),
        request_key: request_key.to_owned(),
    }
}

#[test]
fn project_backup_restores_state_history_named_versions_drafts_and_origin() -> CoreResult<()> {
    let directory = TestDir::new("project-backup").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let mut blobs = FileBlobStore::open(directory.blob_root())?;
    let created = create_project(&mut uow, &create_request(), 1_000)?;
    let asset_ref = seed_asset(&mut uow, &mut blobs, &directory)?;
    let artifact_ref = seed_artifact(&mut uow, &mut blobs, &directory)?;
    let scene = scene_id();

    let applied = apply_commands(
        &mut uow,
        &ApplyCommandsRequest {
            project_id: project_id(),
            base_revision_id: created.initial_revision.revision_id,
            idempotency_key: "backup-scene".to_owned(),
            commands: vec![
                CompositionCommand::AddScene {
                    scene_id: scene.clone(),
                    duration: RationalTime::new(1, 1, 1).expect("duration"),
                },
                CompositionCommand::AddLayer {
                    scene_id: scene.clone(),
                    layer: image_layer(asset_ref.clone()),
                },
                CompositionCommand::SetPrimaryPlacement {
                    placement: PlacementMode::Sequential {
                        ordered_refs: vec![scene.clone()],
                        constraints: Vec::new(),
                    },
                },
            ],
            actor: "test".to_owned(),
        },
        1_100,
    )?;
    let adopted = adopt_prepared_artifacts(
        &mut uow,
        &AdoptPreparedArtifactsRequest {
            project_id: project_id(),
            base_revision_id: applied.revision_id.clone(),
            idempotency_key: "backup-artifact".to_owned(),
            artifacts: vec![artifact_ref.clone()],
            commands: Vec::new(),
            actor: "test".to_owned(),
        },
        1_200,
    )?;
    let head_revision_id = adopted.revision.revision_id;
    let v1 = name_revision(
        &mut uow,
        &NameRevisionRequest {
            project_id: project_id(),
            revision_id: Some(applied.revision_id.clone()),
            label: "v1".to_owned(),
            actor: "test".to_owned(),
        },
        1_300,
    )?;
    let v2 = name_revision(
        &mut uow,
        &NameRevisionRequest {
            project_id: project_id(),
            revision_id: Some(head_revision_id.clone()),
            label: "v2".to_owned(),
            actor: "test".to_owned(),
        },
        1_350,
    )?;

    let selected_payload = serde_json::json!({"script": "selected draft"});
    let mut selected = save_request(
        "test",
        DraftKind::Script,
        DraftTarget::Scene {
            scene_id: scene.clone(),
        },
        selected_payload.clone(),
        "backup-selected-draft",
    );
    selected.base_revision_id = head_revision_id.clone();
    let selected = save_draft(&mut uow, &selected, 1_400)?;
    let mut unselected = save_request(
        "test",
        DraftKind::Storyboard,
        DraftTarget::ProjectRoot,
        serde_json::json!({"cards": []}),
        "backup-unselected-draft",
    );
    unselected.base_revision_id = head_revision_id.clone();
    let unselected = save_draft(&mut uow, &unselected, 1_450)?;

    let archived = set_project_state(
        &mut uow,
        &SetProjectStateRequest {
            project_id: project_id(),
            expected_metadata_version: 1,
            target_state: ProjectState::Archived,
            actor: "test".to_owned(),
        },
        1_500,
    )?;
    let source_project = get_project(&mut uow, &project_id())?.expect("source project");
    assert_eq!(source_project.head_revision_id, head_revision_id);
    assert_eq!(source_project.state, archived.state);
    within_transaction(&mut uow, |repositories| {
        repositories.policy().insert_grant(&ApprovalGrant {
            grant_id: GrantId::new("backup-grant")?,
            workspace_id: workspace_id(),
            project_id: Some(project_id()),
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
            issued_at_ms: 1_600,
            expires_at_ms: None,
            policy_epoch: 1,
            remaining_uses: 1,
            revoked: false,
            revoked_at_ms: None,
        })
    })?;

    let backup = create_project_backup(
        &mut uow,
        &blobs,
        &ProjectBackupRequest {
            workspace_id: workspace_id(),
            project_id: project_id(),
            selected_draft_ids: vec![selected.draft_id.clone()],
            actor: "test".to_owned(),
        },
        2_000,
    )?;
    backup.validate()?;
    assert_eq!(backup.format_version, 1);
    assert_eq!(backup.source_project_id, project_id());
    assert_eq!(backup.source_head_revision_id, head_revision_id);
    assert_eq!(backup.state, ProjectState::Archived);
    assert_eq!(backup.revisions.len(), 3);
    assert_eq!(backup.named_versions.len(), 2);
    assert_eq!(backup.drafts.len(), 1);
    assert_eq!(backup.drafts[0].source_draft_id, selected.draft_id);
    assert!(backup
        .required_assets
        .iter()
        .any(|item| item.asset_id == asset_ref.asset_id));
    assert!(backup
        .required_artifacts
        .iter()
        .any(|item| item.artifact_id == artifact_ref.artifact_id));
    assert!(backup
        .required_content_hashes
        .contains(&asset_ref.content_hash));
    assert!(backup
        .required_content_hashes
        .contains(&artifact_ref.content_hash));

    let restore_request = RestoreProjectBackupRequest {
        workspace_id: workspace_id(),
        backup: backup.clone(),
        project_id: Some(ProjectId::new("restored-backup-project")?),
        name: Some("Restored backup".to_owned()),
        actor: "test".to_owned(),
    };
    let restored = restore_project_backup(&mut uow, &blobs, &restore_request, 2_500)?;
    assert_eq!(restored.project.name, "Restored backup");
    assert_eq!(restored.project.state, ProjectState::Archived);
    assert_eq!(
        restored.project.metadata_version,
        source_project.metadata_version
    );
    assert_eq!(
        restored.project.aggregate_version,
        source_project.aggregate_version
    );
    assert_eq!(
        restored.project.head_revision_number,
        source_project.head_revision_number
    );
    assert_eq!(restored.project.created_at_ms, source_project.created_at_ms);
    assert_eq!(restored.project.updated_at_ms, source_project.updated_at_ms);
    assert_eq!(restored.origin.source_project_id, project_id());
    assert_eq!(restored.origin.source_revision_id, head_revision_id);
    assert_eq!(restored.origin.source_kind, ProjectOriginKind::Backup);
    assert!(restored.origin.source_named_version_id.is_none());
    assert_eq!(restored.revisions.len(), backup.revisions.len());
    let connection = Connection::open(directory.database()).map_err(|error| {
        CoreError::new(
            ErrorCode::Database,
            format!("open backup test database: {error}"),
        )
    })?;
    let grants: i64 = connection
        .query_row("SELECT COUNT(*) FROM policy_grants", [], |row| row.get(0))
        .map_err(|error| {
            CoreError::new(ErrorCode::Database, format!("count backup grants: {error}"))
        })?;
    assert_eq!(grants, 1, "restore must not copy approval grants");

    let mut restored_revision_ids = std::collections::BTreeMap::new();
    for revision in &restored.revisions {
        restored_revision_ids.insert(revision.revision_number, revision.revision_id.clone());
    }
    for (backup_revision, restored_revision) in
        backup.revisions.iter().zip(restored.revisions.iter())
    {
        assert_eq!(
            restored_revision.revision_number,
            backup_revision.revision_number
        );
        assert_eq!(restored_revision.composition, backup_revision.composition);
        assert_eq!(
            restored_revision.adopted_artifacts,
            backup_revision.adopted_artifacts
        );
        assert_ne!(
            restored_revision.revision_id,
            backup_revision.source_revision_id
        );
        let expected_parent = backup_revision
            .parent_revision_number
            .and_then(|number| restored_revision_ids.get(&number).cloned());
        assert_eq!(restored_revision.parent_revision_id, expected_parent);
    }
    assert_eq!(
        restored.project.head_revision_id,
        restored_revision_ids[&backup.head_revision_number]
    );

    assert_eq!(restored.named_versions.len(), 2);
    for backup_version in &backup.named_versions {
        let version = restored
            .named_versions
            .iter()
            .find(|version| version.label == backup_version.label)
            .expect("restored named version");
        assert_eq!(
            version.revision_id,
            restored_revision_ids[&backup_version.revision_number]
        );
        assert_ne!(version.version_id, backup_version.source_version_id);
    }
    assert_eq!(restored.drafts.len(), 1);
    let restored_draft = &restored.drafts[0];
    assert_eq!(restored_draft.payload, selected_payload);
    assert_ne!(restored_draft.draft_id, selected.draft_id);
    assert_eq!(
        restored_draft.base_revision_id,
        restored_revision_ids[&backup.drafts[0].base_revision_number]
    );

    let source_after = get_project(&mut uow, &project_id())?.expect("source after restore");
    assert_eq!(source_after.head_revision_id, head_revision_id);
    assert_eq!(source_after.state, ProjectState::Archived);
    assert_eq!(source_after.name, "Backup project");
    assert_eq!(
        source_after.aggregate_version,
        source_project.aggregate_version
    );
    assert_eq!(
        source_after.metadata_version,
        source_project.metadata_version
    );
    assert_eq!(list_named_versions(&mut uow, &project_id())?.len(), 2);
    assert_eq!(
        list_editing_drafts(&mut uow, &workspace_id(), &project_id(), "test")?.len(),
        2
    );
    assert_eq!(
        get_editing_draft(
            &mut uow,
            &workspace_id(),
            &project_id(),
            "test",
            DraftKind::Script,
            &DraftTarget::Scene { scene_id: scene },
        )?
        .expect("selected draft remains")
        .payload,
        selected_payload
    );
    assert_eq!(unselected.draft_seq, 1);
    assert_eq!(v1.label, "v1");
    assert_eq!(v2.label, "v2");

    let mut tampered = backup.clone();
    tampered.name = "Tampered backup".to_owned();
    let error = restore_project_backup(
        &mut uow,
        &blobs,
        &RestoreProjectBackupRequest {
            workspace_id: workspace_id(),
            backup: tampered,
            project_id: Some(ProjectId::new("tampered-restore")?),
            name: None,
            actor: "test".to_owned(),
        },
        2_600,
    )
    .expect_err("a tampered backup must fail content validation");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert!(get_project(&mut uow, &ProjectId::new("tampered-restore")?)?.is_none());

    assert!(blobs.delete_blob(&asset_ref.content_hash)?);
    let error = restore_project_backup(
        &mut uow,
        &blobs,
        &RestoreProjectBackupRequest {
            workspace_id: workspace_id(),
            backup,
            project_id: Some(ProjectId::new("missing-content-restore")?),
            name: None,
            actor: "test".to_owned(),
        },
        2_700,
    )
    .expect_err("missing referenced content must block restore");
    assert_eq!(error.code, ErrorCode::BlobCorrupt);
    assert!(get_project(&mut uow, &ProjectId::new("missing-content-restore")?)?.is_none());
    Ok(())
}
