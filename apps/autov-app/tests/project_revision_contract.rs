use autov_contracts::composition::{
    Canvas, Color, Composition, ImageLayer, Layer, LayerContent, PlacementMode, Transform,
    COMPOSITION_SCHEMA_VERSION,
};
use autov_contracts::content::{
    Artifact, ArtifactKind, ArtifactRef, Asset, AssetKind, AssetRef, AssetRelationKind,
    ContentHash, Representation, RepresentationKind, RightsRecord,
};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{
    ArtifactId, AssetId, LayerId, ProjectId, RevisionId, SceneId, WorkspaceId,
};
use autov_contracts::project::{
    AdoptPreparedArtifactsRequest, ApplyCommandsRequest, CompositionCommand, CreateProjectRequest,
    PreviewCommandsRequest, UndoLastCommandRequest, VideoGoalSpec,
};
use autov_contracts::time::Fps;
use autov_contracts::time::RationalTime;
use autov_core::compiler::ProductionCompileInput;
use autov_core::ids::revision_id_for;
use autov_core::plan::create_production_plan;
use autov_core::project::{
    adopt_prepared_artifacts, apply_commands, create_project, get_project, get_revision,
    preview_commands, undo_last_command,
};
use autov_core::transaction::within_transaction;
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};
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
    ProjectId::new("project-c02").expect("project id")
}

fn create_request() -> CreateProjectRequest {
    CreateProjectRequest {
        workspace_id: workspace_id(),
        project_id: Some(project_id()),
        name: "C02 contract".to_owned(),
        goal: VideoGoalSpec::new("C02 contract"),
        initial_composition: None,
        actor: "test".to_owned(),
    }
}

fn set_canvas(width: u32, height: u32) -> CompositionCommand {
    CompositionCommand::SetCanvas {
        width,
        height,
        background: Color::opaque(8, 13, 28),
    }
}

fn apply_request(
    base: RevisionId,
    commands: Vec<CompositionCommand>,
    key: &str,
) -> ApplyCommandsRequest {
    ApplyCommandsRequest {
        project_id: project_id(),
        base_revision_id: base,
        idempotency_key: key.to_owned(),
        commands,
        actor: "test".to_owned(),
    }
}

fn image_layer(id: &str, asset: AssetRef) -> Layer {
    Layer {
        id: LayerId::new(id).expect("layer id"),
        parent: None,
        transform: Transform::default(),
        opacity: 1.0,
        content: LayerContent::Image(ImageLayer {
            asset,
            width: 64.0,
            height: 64.0,
        }),

        clip_rect: None,

        overlay_role: None,

        overlay_target: None,
    }
}

#[test]
fn project_revision_cas_replay_and_conflict_are_enforced_by_sqlite() {
    let dir = TestDir::new("c02-cas").expect("temp dir");
    let db = dir.database();
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let created = create_project(&mut uow, &create_request(), 1_000).expect("create project");
    let base = created.initial_revision.revision_id;
    let request = apply_request(base.clone(), vec![set_canvas(640, 360)], "key-1");
    let first = apply_commands(&mut uow, &request, 1_100).expect("first commit");
    assert_eq!(first.revision_number, 2);

    let replay = apply_commands(&mut uow, &request, 1_200).expect("idempotent replay");
    assert_eq!(replay.revision_id, first.revision_id);
    assert_eq!(replay.command_digest, first.command_digest);

    let conflict = apply_commands(
        &mut uow,
        &apply_request(base.clone(), vec![set_canvas(640, 360)], "key-2"),
        1_300,
    )
    .expect_err("stale base must conflict");
    assert_eq!(conflict.code, ErrorCode::RevisionConflict);

    let idempotency_conflict = apply_commands(
        &mut uow,
        &apply_request(base.clone(), vec![set_canvas(800, 450)], "key-1"),
        1_400,
    )
    .expect_err("same key with different commands must conflict");
    assert_eq!(idempotency_conflict.code, ErrorCode::IdempotencyConflict);

    let head = get_project(&mut uow, &project_id())
        .expect("project read")
        .expect("project exists");
    assert_eq!(head.head_revision_id, first.revision_id);
    assert_eq!(head.head_revision_number, 2);
    assert_eq!(head.aggregate_version, 2);
    assert!(get_revision(&mut uow, &first.revision_id)
        .expect("revision read")
        .is_some());
    assert!(get_revision(&mut uow, &base).expect("base read").is_some());
}

#[test]
fn project_creation_rejects_a_legacy_initial_composition() {
    let dir = TestDir::new("c02-legacy-composition").expect("temp dir");
    let db = dir.database();
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let mut composition =
        Composition::empty(Canvas::new(640, 360, Color::opaque(0, 0, 0)).expect("canvas"))
            .expect("composition");
    composition.schema_version = COMPOSITION_SCHEMA_VERSION - 1;
    let request = CreateProjectRequest {
        initial_composition: Some(composition),
        ..create_request()
    };
    let error = create_project(&mut uow, &request, 1_000)
        .expect_err("legacy initial composition must be rejected");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);
}

#[test]
fn adoption_and_source_revision_are_persisted_atomically() {
    let dir = TestDir::new("c02-adopt").expect("temp dir");
    let db = dir.database();
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let created = create_project(&mut uow, &create_request(), 2_000).expect("create project");
    let base = created.initial_revision.revision_id;
    let artifact = Artifact {
        artifact_id: ArtifactId::new("artifact-prepared").expect("artifact id"),
        content_hash: ContentHash::from_bytes(b"prepared bytes"),
        media_type: "image/png".to_owned(),
        byte_len: 14,
        kind: ArtifactKind::Thumbnail,
        created_at_ms: 2_050,
    };
    within_transaction(&mut uow, |repositories| {
        repositories.content().insert_artifact(&artifact)
    })
    .expect("insert prepared artifact");
    let adopted = adopt_prepared_artifacts(
        &mut uow,
        &AdoptPreparedArtifactsRequest {
            project_id: project_id(),
            base_revision_id: base.clone(),
            idempotency_key: "adopt-1".to_owned(),
            artifacts: vec![ArtifactRef::new(
                artifact.artifact_id.clone(),
                artifact.content_hash.clone(),
            )],
            commands: Vec::new(),
            actor: "test".to_owned(),
        },
        2_100,
    )
    .expect("adopt prepared artifact");
    assert_eq!(adopted.revision.revision_number, 2);
    assert_eq!(adopted.revision.parent_revision_id, Some(base));
    assert_eq!(
        adopted.project.head_revision_id,
        adopted.revision.revision_id
    );
    assert_eq!(adopted.revision.adopted_artifacts.len(), 1);
    assert_eq!(
        adopted.revision.adopted_artifacts[0].artifact_id,
        artifact.artifact_id
    );
}

#[test]
fn concurrent_commits_from_the_same_base_only_one_succeeds() {
    let dir = TestDir::new("c02-concurrent").expect("temp dir");
    let db = dir.database();
    {
        let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
        create_project(&mut uow, &create_request(), 3_000).expect("create project");
    }
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let project = get_project(&mut uow, &project_id())
        .expect("read")
        .expect("project");
    drop(uow);
    let base_revision = project.head_revision_id;
    let barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();
    for index in 0..2 {
        let db = db.clone();
        let base = base_revision.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            let mut uow = SqliteUnitOfWork::open(&db).expect("thread sqlite");
            barrier.wait();
            apply_commands(
                &mut uow,
                &apply_request(
                    base,
                    vec![set_canvas(640 + index, 360)],
                    &format!("concurrent-{index}"),
                ),
                3_100,
            )
        }));
    }
    let outcomes: Vec<_> = handles
        .into_iter()
        .map(|handle| handle.join().expect("thread join"))
        .collect();
    assert_eq!(outcomes.iter().filter(|outcome| outcome.is_ok()).count(), 1);
    assert_eq!(
        outcomes
            .iter()
            .filter(
                |outcome| matches!(outcome, Err(error) if error.code == ErrorCode::RevisionConflict)
            )
            .count(),
        1
    );
    let mut uow = SqliteUnitOfWork::open(&db).expect("final sqlite");
    let project = get_project(&mut uow, &project_id())
        .expect("read")
        .expect("project");
    assert_eq!(project.head_revision_number, 2);
}

#[test]
fn injected_idempotency_failure_rolls_back_revision_and_head() {
    let dir = TestDir::new("c02-rollback").expect("temp dir");
    let db = dir.database();
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let created = create_project(&mut uow, &create_request(), 4_000).expect("create project");
    let base = created.initial_revision.revision_id;
    let raw = Connection::open(&db).expect("raw sqlite");
    raw.execute_batch(
        "CREATE TRIGGER inject_idempotency_failure
         BEFORE INSERT ON project_idempotency
         WHEN NEW.idempotency_key = 'trigger-fail'
         BEGIN
           SELECT RAISE(ABORT, 'injected idempotency failure');
         END;",
    )
    .expect("create trigger");
    drop(raw);
    let error = apply_commands(
        &mut uow,
        &apply_request(base.clone(), vec![set_canvas(640, 360)], "trigger-fail"),
        4_100,
    )
    .expect_err("trigger must fail the transaction");
    assert_eq!(error.code, ErrorCode::Database);
    let project = get_project(&mut uow, &project_id())
        .expect("read")
        .expect("project");
    assert_eq!(project.head_revision_id, base);
    assert_eq!(project.head_revision_number, 1);
    assert_eq!(project.aggregate_version, 1);
    let expected_new = revision_id_for(&project_id(), 2).expect("derived id");
    assert!(get_revision(&mut uow, &expected_new)
        .expect("read")
        .is_none());
    let original = get_revision(&mut uow, &base)
        .expect("read")
        .expect("original revision");
    assert_eq!(original.composition, created.initial_revision.composition);
}

#[test]
fn explicit_asset_rebind_preserves_history_and_records_usage_and_lineage() {
    let dir = TestDir::new("content-rebind").expect("temp dir");
    let db = dir.database();
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let created = create_project(&mut uow, &create_request(), 5_000).expect("create project");
    let old_hash = ContentHash::from_bytes(b"old image bytes");
    let new_hash = ContentHash::from_bytes(b"new image bytes");
    let old_asset = Asset {
        asset_id: AssetId::new("asset-old").expect("asset id"),
        content_hash: old_hash.clone(),
        media_type: "image/png".to_owned(),
        byte_len: 15,
        original_name: Some("old.png".to_owned()),
        rights: RightsRecord::default(),
        created_at_ms: 5_001,
        kind: AssetKind::SourceAsset,
    };
    let new_asset = Asset {
        asset_id: AssetId::new("asset-new").expect("asset id"),
        content_hash: new_hash.clone(),
        media_type: "image/png".to_owned(),
        byte_len: 15,
        original_name: Some("new.png".to_owned()),
        rights: RightsRecord::default(),
        created_at_ms: 5_002,
        kind: AssetKind::SourceAsset,
    };
    within_transaction(&mut uow, |repositories| {
        repositories.content().insert_asset(&old_asset)?;
        repositories.content().insert_asset(&new_asset)?;
        Ok(())
    })
    .expect("insert assets");
    let scene_id = SceneId::new("scene-1").expect("scene id");
    let layer_id = LayerId::new("image").expect("layer id");
    let old_ref = AssetRef {
        asset_id: old_asset.asset_id.clone(),
        content_hash: old_hash,
    };
    let new_ref = AssetRef {
        asset_id: new_asset.asset_id.clone(),
        content_hash: new_hash,
    };
    let added = apply_commands(
        &mut uow,
        &apply_request(
            created.initial_revision.revision_id.clone(),
            vec![
                CompositionCommand::AddScene {
                    scene_id: scene_id.clone(),
                    duration: RationalTime::new(1, 1, 1).expect("time"),
                },
                CompositionCommand::AddLayer {
                    scene_id: scene_id.clone(),
                    layer: image_layer("image", old_ref.clone()),
                },
                CompositionCommand::SetPrimaryPlacement {
                    placement: PlacementMode::Sequential {
                        ordered_refs: vec![scene_id.clone()],
                        constraints: Vec::new(),
                    },
                },
            ],
            "add-image",
        ),
        5_100,
    )
    .expect("add image layer");
    let rebound = apply_commands(
        &mut uow,
        &apply_request(
            added.revision_id.clone(),
            vec![CompositionCommand::SetLayerAsset {
                scene_id: scene_id.clone(),
                layer_id: layer_id.clone(),
                asset: new_ref.clone(),
            }],
            "rebind-image",
        ),
        5_200,
    )
    .expect("rebind image layer");
    let old_revision = get_revision(&mut uow, &added.revision_id)
        .expect("read old revision")
        .expect("old revision exists");
    let new_revision = get_revision(&mut uow, &rebound.revision_id)
        .expect("read new revision")
        .expect("new revision exists");
    let LayerContent::Image(old_image) = &old_revision.composition.scenes[0].layers[0].content
    else {
        panic!("old layer must remain an image");
    };
    let LayerContent::Image(new_image) = &new_revision.composition.scenes[0].layers[0].content
    else {
        panic!("new layer must remain an image");
    };
    assert_eq!(old_image.asset, old_ref);
    assert_eq!(new_image.asset, new_ref);

    let old_usages = within_transaction(&mut uow, |repositories| {
        repositories
            .content()
            .list_asset_usages(&old_asset.asset_id)
    })
    .expect("old usages");
    let new_usages = within_transaction(&mut uow, |repositories| {
        repositories
            .content()
            .list_asset_usages(&new_asset.asset_id)
    })
    .expect("new usages");
    assert_eq!(old_usages.len(), 1);
    assert_eq!(new_usages.len(), 1);
    assert_eq!(
        new_usages[0].revision_id.as_ref(),
        Some(&rebound.revision_id)
    );
    assert_eq!(new_usages[0].purpose, "image_layer");
    let relations = within_transaction(&mut uow, |repositories| {
        repositories
            .content()
            .list_asset_relations(&old_asset.asset_id)
    })
    .expect("relations");
    assert_eq!(relations.len(), 1);
    assert_eq!(relations[0].relation_kind, AssetRelationKind::ReboundFrom);
    assert_eq!(relations[0].from_asset_id, old_asset.asset_id);
    assert_eq!(relations[0].to_asset_id, new_asset.asset_id);
    assert_eq!(
        relations[0].revision_id.as_ref(),
        Some(&rebound.revision_id)
    );
}

#[test]
fn production_requires_original_or_mezzanine_representation() {
    let dir = TestDir::new("proxy-production").expect("temp dir");
    let db = dir.database();
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let created = create_project(&mut uow, &create_request(), 6_000).expect("create project");
    let asset_hash = ContentHash::from_bytes(b"proxy-only bytes");
    let asset = Asset {
        asset_id: AssetId::new("asset-proxy").expect("asset id"),
        content_hash: asset_hash.clone(),
        media_type: "image/png".to_owned(),
        byte_len: 16,
        original_name: Some("proxy.png".to_owned()),
        rights: RightsRecord::default(),
        created_at_ms: 6_001,
        kind: AssetKind::MediaAsset,
    };
    within_transaction(&mut uow, |repositories| {
        repositories.content().insert_asset(&asset)?;
        repositories
            .content()
            .insert_representation(&Representation {
                representation_id: "asset-proxy-preview".to_owned(),
                asset_id: asset.asset_id.clone(),
                artifact_id: None,
                content_hash: asset_hash.clone(),
                purpose: "proxy".to_owned(),
                media_type: "image/png".to_owned(),
                created_at_ms: 6_002,
                representation_kind: RepresentationKind::Proxy,
            })
    })
    .expect("insert proxy asset");
    let scene_id = SceneId::new("scene-1").expect("scene id");
    let asset_ref = AssetRef {
        asset_id: asset.asset_id.clone(),
        content_hash: asset_hash.clone(),
    };
    let added = apply_commands(
        &mut uow,
        &apply_request(
            created.initial_revision.revision_id.clone(),
            vec![
                CompositionCommand::AddScene {
                    scene_id: scene_id.clone(),
                    duration: RationalTime::new(1, 1, 1).expect("time"),
                },
                CompositionCommand::AddLayer {
                    scene_id: scene_id.clone(),
                    layer: image_layer("image", asset_ref.clone()),
                },
                CompositionCommand::SetPrimaryPlacement {
                    placement: PlacementMode::Sequential {
                        ordered_refs: vec![scene_id],
                        constraints: Vec::new(),
                    },
                },
            ],
            "add-proxied-image",
        ),
        6_100,
    )
    .expect("add image layer");
    let input = ProductionCompileInput {
        fps: Fps::new(30, 1).expect("fps"),
        fonts: vec![FontResource {
            family: "Noto Sans SC".to_owned(),
            path: "unused.ttf".to_owned(),
            sha256: ContentHash::from_bytes(b"font"),
        }],
        video_codec: None,

        audio_sample_rate: None,
    };
    let blobs = FileBlobStore::open(dir.path.join(".autov")).expect("blobs");
    let error = create_production_plan(
        &mut uow,
        &blobs,
        &project_id(),
        Some(&added.revision_id),
        &input,
    )
    .expect_err("proxy-only representation must be rejected for production");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert!(error.message.contains("Original or Mezzanine"));

    within_transaction(&mut uow, |repositories| {
        repositories
            .content()
            .insert_representation(&Representation {
                representation_id: "asset-proxy-original".to_owned(),
                asset_id: asset.asset_id.clone(),
                artifact_id: None,
                content_hash: asset_hash.clone(),
                purpose: "original".to_owned(),
                media_type: "image/png".to_owned(),
                created_at_ms: 6_200,
                representation_kind: RepresentationKind::Original,
            })
    })
    .expect("insert original representation");
    let plan = create_production_plan(
        &mut uow,
        &blobs,
        &project_id(),
        Some(&added.revision_id),
        &input,
    )
    .expect("original representation permits production");
    assert_eq!(
        plan.contract.purpose,
        autov_contracts::plan::PlanPurpose::Production
    );
}
use autov_contracts::capability::FontResource;

#[test]
fn preview_commands_is_read_only_and_undo_restores_parent_with_new_revision() {
    let dir = TestDir::new("c02-preview-undo").expect("temp dir");
    let db = dir.database();
    let mut uow = SqliteUnitOfWork::open(&db).expect("open sqlite");
    let created = create_project(&mut uow, &create_request(), 1_000).expect("create project");
    let base = created.initial_revision.revision_id.clone();
    let base_composition = created.initial_revision.composition.clone();
    let before_head = get_project(&mut uow, &project_id())
        .expect("project read")
        .expect("project exists");

    let preview = preview_commands(
        &mut uow,
        &PreviewCommandsRequest {
            project_id: project_id(),
            base_revision_id: base.clone(),
            commands: vec![set_canvas(640, 360)],
        },
    )
    .expect("preview commands");
    assert_ne!(preview.diff.before_hash, preview.diff.after_hash);
    assert!(!preview.diff.changed_objects.is_empty());
    assert_eq!(preview.diff.base_revision_id, base);
    let after_preview = get_project(&mut uow, &project_id())
        .expect("project read")
        .expect("project exists");
    assert_eq!(after_preview.head_revision_id, base);
    assert_eq!(
        after_preview.aggregate_version,
        before_head.aggregate_version
    );
    let invalid_preview = preview_commands(
        &mut uow,
        &PreviewCommandsRequest {
            project_id: project_id(),
            base_revision_id: base.clone(),
            commands: vec![CompositionCommand::SetLayerOpacity {
                scene_id: SceneId::new("missing-scene").expect("scene id"),
                layer_id: LayerId::new("missing-layer").expect("layer id"),
                opacity: 0.5,
            }],
        },
    )
    .expect_err("invalid command must be rejected in preview");
    assert!(
        invalid_preview.code == ErrorCode::NotFound
            || invalid_preview.code == ErrorCode::ValidationFailed
            || invalid_preview.code == ErrorCode::MissingInput
    );

    let applied = apply_commands(
        &mut uow,
        &apply_request(
            base.clone(),
            vec![set_canvas(640, 360)],
            "preview-undo-apply",
        ),
        1_200,
    )
    .expect("apply previewed command");
    let undo = undo_last_command(
        &mut uow,
        &UndoLastCommandRequest {
            project_id: project_id(),
            base_revision_id: applied.revision_id.clone(),
            idempotency_key: "preview-undo".to_owned(),
            actor: "test".to_owned(),
        },
        1_300,
    )
    .expect("undo last command");
    assert_eq!(undo.revision_number, 3);
    assert_eq!(undo.parent_revision_id, applied.revision_id);
    let undone = get_revision(&mut uow, &undo.revision_id)
        .expect("undo revision read")
        .expect("undo revision exists");
    assert_eq!(undone.composition, base_composition);
    let head_after_undo = get_project(&mut uow, &project_id())
        .expect("project read")
        .expect("project exists");
    assert_eq!(head_after_undo.head_revision_id, undo.revision_id);
    let replay = undo_last_command(
        &mut uow,
        &UndoLastCommandRequest {
            project_id: project_id(),
            base_revision_id: applied.revision_id,
            idempotency_key: "preview-undo".to_owned(),
            actor: "test".to_owned(),
        },
        1_400,
    )
    .expect("idempotent undo replay");
    assert_eq!(replay.revision_id, undo.revision_id);
}

#[test]
fn scenario_kit_upgrade_replaces_revision_pin_and_preserves_old_revision() {
    use autov_contracts::component_pack::ComponentPackLicense;
    use autov_contracts::ids::PackId;
    use autov_contracts::pack_document::{PackDocumentKind, UpgradePackRequest};
    use autov_contracts::scenario_kit::{ScenarioKitManifest, SCENARIO_KIT_SCHEMA_VERSION};
    use autov_contracts::template_pack::TemplatePackPin;
    use autov_core::pack_documents::{register_scenario_kit, upgrade_pack_document};

    let dir = TestDir::new("c02-pack-pin-upgrade").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(&dir.database()).expect("open sqlite");
    let created = create_project(&mut uow, &create_request(), 1_000).expect("create project");
    let license = ComponentPackLicense {
        identifier: "Apache-2.0".to_owned(),
        notice: None,
    };
    let manifest = |version: &str, feature: &str| ScenarioKitManifest {
        schema_version: SCENARIO_KIT_SCHEMA_VERSION,
        pack_id: PackId::new("pack-pin-upgrade").expect("pack id"),
        version: version.to_owned(),
        license: license.clone(),
        allowed_features: std::collections::BTreeSet::from([feature.to_owned()]),
        templates: vec![TemplatePackPin {
            pack_id: PackId::new("pack-template").expect("template pack id"),
            version: "1.0.0".to_owned(),
            template_id: "card".to_owned(),
        }],
        components: Vec::new(),
        knowledge_refs: Vec::new(),
        skills: Vec::new(),
        recipes: Vec::new(),
        review_rule_refs: Vec::new(),
        examples: Vec::new(),
    };
    register_scenario_kit(&mut uow, &manifest("1.0.0", "2d"), "review:kit@1", 1_100)
        .expect("register kit v1");
    register_scenario_kit(&mut uow, &manifest("1.1.0", "2d"), "review:kit@1.1", 1_200)
        .expect("register kit v1.1");
    let base = created.initial_revision.revision_id.clone();
    let request = |base: RevisionId, version: &str, key: &str| UpgradePackRequest {
        project_id: project_id(),
        base_revision_id: base,
        idempotency_key: key.to_owned(),
        kind: PackDocumentKind::ScenarioKit,
        pack_id: PackId::new("pack-pin-upgrade").expect("pack id"),
        to_version: version.to_owned(),
        actor: "test".to_owned(),
    };
    let first = upgrade_pack_document(
        &mut uow,
        &request(base.clone(), "1.0.0", "pin-kit-1"),
        1_300,
    )
    .expect("bind initial pin");
    assert!(first.previous_pin.is_none());
    assert_eq!(first.new_pin.version, "1.0.0");
    let first_revision = get_revision(&mut uow, &first.revision_id)
        .expect("read first upgrade revision")
        .expect("revision exists");
    assert_eq!(
        first_revision.pack_document_pins,
        vec![first.new_pin.clone()]
    );

    let second = upgrade_pack_document(
        &mut uow,
        &request(first.revision_id.clone(), "1.1.0", "pin-kit-2"),
        1_400,
    )
    .expect("upgrade pin");
    assert_eq!(
        second.previous_pin.as_ref().expect("previous pin").version,
        "1.0.0"
    );
    assert_eq!(second.new_pin.version, "1.1.0");
    let prior = get_revision(&mut uow, &first.revision_id)
        .expect("read prior revision")
        .expect("prior revision exists");
    assert_eq!(prior.pack_document_pins[0].version, "1.0.0");
    let latest = get_revision(&mut uow, &second.revision_id)
        .expect("read latest revision")
        .expect("latest revision exists");
    assert_eq!(latest.pack_document_pins[0].version, "1.1.0");

    let replay = upgrade_pack_document(
        &mut uow,
        &request(first.revision_id.clone(), "1.1.0", "pin-kit-2"),
        1_500,
    )
    .expect("idempotent upgrade replay");
    assert_eq!(replay.revision_id, second.revision_id);
    let stale = upgrade_pack_document(
        &mut uow,
        &request(first.revision_id, "1.1.0", "pin-kit-3"),
        1_600,
    )
    .expect_err("stale base must conflict");
    assert_eq!(stale.code, ErrorCode::RevisionConflict);
}

#[test]
fn dsl_preview_uses_normal_command_validation_and_never_writes() {
    use autov_core::composition_dsl::preview_composition_dsl;

    let dir = TestDir::new("c02-dsl-preview").expect("temp dir");
    let mut uow = SqliteUnitOfWork::open(&dir.database()).expect("open sqlite");
    let created = create_project(&mut uow, &create_request(), 1_000).expect("create project");
    std::fs::create_dir_all(dir.path.join(".autov")).expect("workspace dir");
    let blobs = FileBlobStore::open(dir.path.join(".autov")).expect("blobs");
    let before = get_project(&mut uow, &project_id())
        .expect("project read")
        .expect("project exists");
    let source = r#"{
      "schema_version": 1,
      "commands": [{"command":"set_canvas","width":640,"height":360,"background":{"r":8,"g":13,"b":28,"a":255}}]
    }"#;
    let preview = preview_composition_dsl(
        &mut uow,
        &blobs,
        &project_id(),
        &created.initial_revision.revision_id,
        source,
    )
    .expect("dsl preview");
    assert_ne!(preview.diff.before_hash, preview.diff.after_hash);
    let after = get_project(&mut uow, &project_id())
        .expect("project read")
        .expect("project exists");
    assert_eq!(after.head_revision_id, before.head_revision_id);
    assert_eq!(after.aggregate_version, before.aggregate_version);

    let cue_source = r#"{
      "schema_version": 1,
      "commands": [{"command":"set_canvas","width":640,"height":360,"background":{"r":8,"g":13,"b":28,"a":255}}],
      "cues": [{"cue_id":"missing-cue","target_id":"title"}]
    }"#;
    let error = preview_composition_dsl(
        &mut uow,
        &blobs,
        &project_id(),
        &created.initial_revision.revision_id,
        cue_source,
    )
    .expect_err("unresolved cue must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(
        error.details.as_ref().expect("details")["diagnostics"][0]["pointer"],
        "/cues/0"
    );
    let after_error = get_project(&mut uow, &project_id())
        .expect("project read")
        .expect("project exists");
    assert_eq!(after_error.head_revision_id, before.head_revision_id);
    assert_eq!(after_error.aggregate_version, before.aggregate_version);
}
