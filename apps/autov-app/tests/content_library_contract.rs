use autov_app::service::HostService;
use autov_contracts::api::{HostRequest, HostResponse};
use autov_contracts::capability::{
    FontResource, MediaComposeRequest, MediaComposeResult, MediaProbeRequest, MediaProbeResult,
    RenderSpec, RenderedFrames,
};
use autov_contracts::composition::{ImageLayer, Layer, LayerContent, PlacementMode, Transform};
use autov_contracts::content::{
    Asset, AssetKind, AssetRef, ContentHash, Representation, RepresentationKind, RightsRecord,
    RightsStatus,
};
use autov_contracts::content_library::{
    AssetAccessScope, AssetReferencePurpose, AttachAssetRequest, DetachAssetRequest,
    ListProjectAssetsRequest, RevokeAssetAccessRequest, SearchAssetLibraryRequest,
    SetAssetAccessScopeRequest,
};
use autov_contracts::draft::{DraftKind, DraftTarget, SaveDraftRequest};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{AssetId, LayerId, ProjectId, SceneId, WorkspaceId};
use autov_contracts::ports::{
    BlobStore, CancelToken, MediaComposeProvider, MediaProbeProvider, Providers, Scene2DRenderer,
    UnitOfWork,
};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, ForkProjectRequest,
    NameRevisionRequest, ProjectCopyResult, ProjectCreateResult, RestoreNamedVersionRequest,
    VideoGoalSpec,
};
use autov_contracts::project_backup::{ProjectBackupRequest, RestoreProjectBackupRequest};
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
            "content library tests do not execute render nodes",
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
            "content library tests do not execute media probe nodes",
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
            "content library tests do not execute compose nodes",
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

fn granted_rights() -> RightsRecord {
    RightsRecord {
        status: RightsStatus::Declared,
        access_right: RightsStatus::Declared,
        use_right: RightsStatus::Declared,
        ..RightsRecord::default()
    }
}

fn create_project(
    service: &HostService,
    id: &str,
    name: &str,
) -> Result<ProjectCreateResult, Box<dyn std::error::Error>> {
    let response = service.handle(HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
        workspace_id: workspace_id(),
        project_id: Some(ProjectId::new(id)?),
        name: name.to_owned(),
        goal: VideoGoalSpec::new(name),
        initial_composition: None,
        actor: "test".to_owned(),
    })));
    match response {
        HostResponse::ProjectCreated(result) => Ok(result),
        other => panic!("project create failed: {other:?}"),
    }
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

fn seed_asset(
    uow: &mut SqliteUnitOfWork,
    directory: &TestDir,
    asset_id: &str,
    original_name: &str,
    bytes: &[u8],
    with_original: bool,
) -> CoreResult<AssetRef> {
    let source_path = directory.path.join(format!("{asset_id}.bin"));
    std::fs::write(&source_path, bytes).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!("failed to write test asset source: {error}"),
        )
    })?;
    let mut blobs = FileBlobStore::open(directory.path.join(".autov"))?;
    let stored = blobs.put_file(&source_path)?;
    let asset = Asset {
        asset_id: AssetId::new(asset_id)?,
        content_hash: stored.content_hash.clone(),
        media_type: "image/png".to_owned(),
        byte_len: stored.byte_len,
        original_name: Some(original_name.to_owned()),
        rights: granted_rights(),
        created_at_ms: 1,
        kind: AssetKind::MediaAsset,
    };
    uow.transaction(&mut |repositories| {
        repositories.content().insert_asset(&asset)?;
        if with_original {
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
                })?;
        }
        Ok(())
    })?;
    Ok(AssetRef {
        asset_id: asset.asset_id,
        content_hash: asset.content_hash,
    })
}

fn attach_request(
    project_id: &ProjectId,
    asset: &AssetRef,
    purpose: AssetReferencePurpose,
    request_key: &str,
) -> AttachAssetRequest {
    AttachAssetRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
        asset_id: asset.asset_id.clone(),
        content_hash: asset.content_hash.clone(),
        purpose,
        actor: "test".to_owned(),
        request_key: request_key.to_owned(),
    }
}

fn attach(
    service: &HostService,
    project_id: &ProjectId,
    asset: &AssetRef,
    purpose: AssetReferencePurpose,
    request_key: &str,
) -> HostResponse {
    service.handle(HostRequest::AttachAsset(attach_request(
        project_id,
        asset,
        purpose,
        request_key,
    )))
}

fn list_assets(service: &HostService, project_id: &ProjectId) -> HostResponse {
    service.handle(HostRequest::ListProjectAssets(ListProjectAssetsRequest {
        workspace_id: workspace_id(),
        project_id: project_id.clone(),
    }))
}

fn image_commands(scene_id: &SceneId, asset: &AssetRef) -> Vec<CompositionCommand> {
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

fn apply_image_commands(
    service: &HostService,
    project: &ProjectCreateResult,
    scene_id: &SceneId,
    asset: &AssetRef,
    key: &str,
) -> Result<autov_contracts::project::CommandResult, Box<dyn std::error::Error>> {
    let response = service.handle(HostRequest::ApplyCommands(ApplyCommandsRequest {
        project_id: project.project.project_id.clone(),
        base_revision_id: project.initial_revision.revision_id.clone(),
        idempotency_key: key.to_owned(),
        commands: image_commands(scene_id, asset),
        actor: "test".to_owned(),
    }));
    match response {
        HostResponse::CommandsApplied(result) => Ok(result),
        other => panic!("apply commands failed: {other:?}"),
    }
}

#[test]
fn asset_library_scope_attach_idempotency_and_revocation() -> Result<(), Box<dyn std::error::Error>>
{
    let directory = TestDir::new("asset-library")?;
    let service = service(&directory);
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let project_a = ProjectId::new("library-a")?;
    let project_b = ProjectId::new("library-b")?;
    let project_a_created = create_project(&service, "library-a", "Library A")?;
    create_project(&service, "library-b", "Library B")?;
    let first = seed_asset(
        &mut uow,
        &directory,
        "asset-first",
        "same-name.png",
        b"first",
        false,
    )?;
    let second = seed_asset(
        &mut uow,
        &directory,
        "asset-second",
        "same-name.png",
        b"second",
        false,
    )?;
    let private = seed_asset(
        &mut uow,
        &directory,
        "asset-private",
        "private.png",
        b"private",
        false,
    )?;
    assert_ne!(first.content_hash, second.content_hash);
    let scoped = service.handle(HostRequest::SetAssetAccessScope(
        SetAssetAccessScopeRequest {
            workspace_id: workspace_id(),
            asset_id: private.asset_id.clone(),
            scope: AssetAccessScope::Project,
            owner_project_id: Some(project_a.clone()),
            actor: "test".to_owned(),
        },
    ));
    assert!(matches!(
        scoped,
        HostResponse::AssetAccess(access)
            if access.scope == AssetAccessScope::Project
                && access.owner_project_id.as_ref() == Some(&project_a)
    ));

    let search_a = service.handle(HostRequest::SearchAssetLibrary(SearchAssetLibraryRequest {
        workspace_id: workspace_id(),
        project_id: project_a.clone(),
        query: "same-name".to_owned(),
        include_unavailable: false,
    }));
    let search_a = match search_a {
        HostResponse::AssetLibrary(entries) => entries,
        other => panic!("library search failed: {other:?}"),
    };
    assert_eq!(search_a.len(), 2);
    let found = search_a
        .iter()
        .map(|entry| {
            (
                entry.asset.asset_id.clone(),
                entry.asset.content_hash.clone(),
                entry.asset.original_name.clone(),
            )
        })
        .collect::<Vec<_>>();
    assert!(found.iter().any(|(id, hash, name)| {
        *id == first.asset_id
            && *hash == first.content_hash
            && name.as_deref() == Some("same-name.png")
    }));
    assert!(found.iter().any(|(id, hash, name)| {
        *id == second.asset_id
            && *hash == second.content_hash
            && name.as_deref() == Some("same-name.png")
    }));

    let search_b = service.handle(HostRequest::SearchAssetLibrary(SearchAssetLibraryRequest {
        workspace_id: workspace_id(),
        project_id: project_b.clone(),
        query: String::new(),
        include_unavailable: false,
    }));
    assert!(matches!(
        search_b,
        HostResponse::AssetLibrary(entries)
            if !entries.iter().any(|entry| entry.asset.asset_id == private.asset_id)
    ));
    for query in [
        first.asset_id.as_str().to_owned(),
        first.content_hash.as_str()[..16].to_owned(),
    ] {
        let exact = service.handle(HostRequest::SearchAssetLibrary(SearchAssetLibraryRequest {
            workspace_id: workspace_id(),
            project_id: project_b.clone(),
            query,
            include_unavailable: false,
        }));
        assert!(matches!(
            exact,
            HostResponse::AssetLibrary(entries)
                if entries.len() == 1 && entries[0].asset.asset_id == first.asset_id
        ));
    }

    let denied = expect_error(
        attach(
            &service,
            &project_b,
            &private,
            AssetReferencePurpose::Editing,
            "private-attach",
        ),
        ErrorCode::AuthorizationRequired,
    );
    assert_eq!(
        denied
            .details
            .as_ref()
            .and_then(|details| details["reason"].as_str()),
        Some("asset_not_in_project_scope")
    );
    let mut wrong_hash = attach_request(
        &project_b,
        &first,
        AssetReferencePurpose::Editing,
        "wrong-hash",
    );
    wrong_hash.content_hash = ContentHash::from_bytes(b"not-the-asset");
    expect_error(
        service.handle(HostRequest::AttachAsset(wrong_hash)),
        ErrorCode::ValidationFailed,
    );
    let attached = service.handle(HostRequest::AttachAsset(attach_request(
        &project_b,
        &first,
        AssetReferencePurpose::Editing,
        "attach-first",
    )));
    let reference = match attached {
        HostResponse::AssetAttached(result) if result.created => result.reference,
        other => panic!("asset attach failed: {other:?}"),
    };
    assert_eq!(reference.project_id, project_b);
    assert_eq!(reference.asset_id, first.asset_id);
    assert_eq!(reference.purpose, AssetReferencePurpose::Editing);
    assert_eq!(reference.access_scope, AssetAccessScope::Workspace);
    let replay = attach(
        &service,
        &project_b,
        &first,
        AssetReferencePurpose::Editing,
        "attach-first",
    );
    assert!(matches!(
        replay,
        HostResponse::AssetAttached(result) if !result.created && result.reference == reference
    ));
    expect_error(
        attach(
            &service,
            &project_b,
            &first,
            AssetReferencePurpose::Production,
            "attach-first",
        ),
        ErrorCode::IdempotencyConflict,
    );
    let production = attach(
        &service,
        &project_b,
        &first,
        AssetReferencePurpose::Production,
        "attach-first-production",
    );
    assert!(matches!(
        production,
        HostResponse::AssetAttached(result) if result.created
            && result.reference.purpose == AssetReferencePurpose::Production
    ));
    let attach_a = attach(
        &service,
        &project_a,
        &first,
        AssetReferencePurpose::Editing,
        "attach-a-first",
    );
    assert!(matches!(
        attach_a,
        HostResponse::AssetAttached(result) if result.created && result.reference.project_id == project_a
    ));
    assert!(matches!(
        list_assets(&service, &project_b),
        HostResponse::ProjectAssets(entries)
            if entries.len() == 2 && entries.iter().all(|entry| entry.available)
    ));
    let detach = service.handle(HostRequest::DetachAsset(DetachAssetRequest {
        workspace_id: workspace_id(),
        project_id: project_b.clone(),
        asset_id: first.asset_id.clone(),
        content_hash: first.content_hash.clone(),
        purpose: AssetReferencePurpose::Editing,
        actor: "test".to_owned(),
    }));
    assert!(matches!(
        detach,
        HostResponse::AssetDetached(result) if result.removed
    ));
    assert!(matches!(
        list_assets(&service, &project_b),
        HostResponse::ProjectAssets(entries)
            if entries.len() == 1
                && entries[0].reference.purpose == AssetReferencePurpose::Production
    ));
    assert!(matches!(
        list_assets(&service, &project_a),
        HostResponse::ProjectAssets(entries)
            if entries.len() == 1
                && entries[0].reference.purpose == AssetReferencePurpose::Editing
    ));
    assert!(matches!(
        service.handle(HostRequest::GetAsset { asset_id: first.asset_id.clone() }),
        HostResponse::Asset(Some(detail)) if detail.asset.content_hash == first.content_hash
    ));
    let gc = service.handle(HostRequest::PreviewContentGc);
    assert!(matches!(
        gc,
        HostResponse::ContentGcPreview(preview)
            if preview.root_hashes.contains(&first.content_hash)
                && !preview
                    .candidate_blobs
                    .iter()
                    .any(|blob| blob.content_hash == first.content_hash)
    ));

    assert!(matches!(
        attach(&service, &project_a, &private, AssetReferencePurpose::Editing, "attach-private"),
        HostResponse::AssetAttached(result) if result.created
    ));
    let _ = apply_image_commands(
        &service,
        &project_a_created,
        &SceneId::new("private-scene")?,
        &private,
        "add-private-image",
    )?;
    expect_error(
        service.handle(HostRequest::ForkProject(ForkProjectRequest {
            workspace_id: workspace_id(),
            source_project_id: project_a.clone(),
            source_revision_id: None,
            project_id: Some(ProjectId::new("private-copy")?),
            name: Some("Private copy".to_owned()),
            actor: "test".to_owned(),
        })),
        ErrorCode::AuthorizationRequired,
    );
    let revoked = service.handle(HostRequest::RevokeAssetAccess(RevokeAssetAccessRequest {
        workspace_id: workspace_id(),
        asset_id: private.asset_id.clone(),
        actor: "test".to_owned(),
    }));
    assert!(matches!(
        revoked,
        HostResponse::AssetRevoked(asset)
            if asset.rights.access_right == RightsStatus::Rejected
                && asset.rights.use_right == RightsStatus::Rejected
    ));
    expect_error(
        attach(
            &service,
            &project_a,
            &private,
            AssetReferencePurpose::Production,
            "after-revoke",
        ),
        ErrorCode::AuthorizationRequired,
    );
    let affected = list_assets(&service, &project_a);
    assert!(matches!(
        affected,
        HostResponse::ProjectAssets(entries)
            if entries.iter().any(|entry| entry.reference.asset_id == private.asset_id
                && !entry.available)
    ));
    let draft = SaveDraftRequest {
        workspace_id: workspace_id(),
        project_id: project_a.clone(),
        actor_id: "test".to_owned(),
        kind: DraftKind::Script,
        target: DraftTarget::ProjectRoot,
        base_revision_id: project_a_created.project.head_revision_id.clone(),
        expected_seq: 0,
        payload: serde_json::json!({"text": "draft"}),
        asset_refs: vec![private.clone()],
        request_key: "revoked-draft".to_owned(),
    };
    expect_error(
        service.handle(HostRequest::SaveDraft(draft)),
        ErrorCode::AuthorizationRequired,
    );
    Ok(())
}

#[test]
fn revocation_blocks_new_revision_and_production_but_keeps_history(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("asset-revocation")?;
    let service = service(&directory);
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let project = create_project(&service, "revoke-project", "Revoke project")?;
    let project_id = project.project.project_id.clone();
    let asset = seed_asset(
        &mut uow,
        &directory,
        "asset-revoked",
        "scene.png",
        b"revoked-production-bytes",
        true,
    )?;
    assert!(matches!(
        attach(&service, &project_id, &asset, AssetReferencePurpose::Editing, "attach-production-asset"),
        HostResponse::AssetAttached(result) if result.created
    ));
    assert!(matches!(
        attach(&service, &project_id, &asset, AssetReferencePurpose::Production, "attach-production-purpose"),
        HostResponse::AssetAttached(result) if result.created
    ));
    let scene_id = SceneId::new("scene-1")?;
    let applied = apply_image_commands(&service, &project, &scene_id, &asset, "add-image")?;
    assert!(matches!(
        service.handle(HostRequest::RevisionGet {
            revision_id: applied.revision_id.clone(),
        }),
        HostResponse::Revision(Some(revision))
            if revision.composition.scenes.iter().any(|scene| scene.id == scene_id)
    ));
    let revoked = service.handle(HostRequest::RevokeAssetAccess(RevokeAssetAccessRequest {
        workspace_id: workspace_id(),
        asset_id: asset.asset_id.clone(),
        actor: "test".to_owned(),
    }));
    assert!(matches!(revoked, HostResponse::AssetRevoked(_)));
    let history = service.handle(HostRequest::RevisionGet {
        revision_id: applied.revision_id.clone(),
    });
    assert!(matches!(history, HostResponse::Revision(Some(_))));
    let blocked = expect_error(
        service.handle(HostRequest::ApplyCommands(ApplyCommandsRequest {
            project_id: project_id.clone(),
            base_revision_id: applied.revision_id.clone(),
            idempotency_key: "blocked-scene".to_owned(),
            commands: vec![CompositionCommand::AddScene {
                scene_id: SceneId::new("scene-2")?,
                duration: RationalTime::new(1, 1, 1)?,
            }],
            actor: "test".to_owned(),
        })),
        ErrorCode::AuthorizationRequired,
    );
    assert_eq!(
        blocked
            .details
            .as_ref()
            .and_then(|details| details["reason"].as_str()),
        Some("asset_access_revoked")
    );
    let create_plan = service.handle(HostRequest::CreateProductionPlan(
        autov_contracts::api::CreateProductionPlanRequest {
            project_id: project_id.clone(),
            revision_id: Some(applied.revision_id),
            fps: Fps::new(30, 1)?,
            fonts: vec![FontResource {
                family: "Noto Sans SC".to_owned(),
                path: "unused.ttf".to_owned(),
                sha256: ContentHash::from_bytes(b"font"),
            }],
            video_codec: None,
        },
    ));
    let plan_error = expect_error(create_plan, ErrorCode::AuthorizationRequired);
    assert_eq!(
        plan_error
            .details
            .as_ref()
            .and_then(|details| details["reason"].as_str()),
        Some("asset_access_revoked")
    );
    Ok(())
}

#[test]
fn project_copy_version_restore_and_backup_keep_independent_references(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("asset-copy-references")?;
    let service = service(&directory);
    let mut uow = SqliteUnitOfWork::open(directory.database())?;
    let project = create_project(&service, "copy-source", "Copy source")?;
    let source_id = project.project.project_id.clone();
    let asset = seed_asset(
        &mut uow,
        &directory,
        "asset-copy",
        "copy.png",
        b"copy-reference-bytes",
        true,
    )?;
    assert!(matches!(
        attach(&service, &source_id, &asset, AssetReferencePurpose::Editing, "source-attach-edit"),
        HostResponse::AssetAttached(result) if result.created
    ));
    let scene_id = SceneId::new("scene-1")?;
    let applied = apply_image_commands(&service, &project, &scene_id, &asset, "copy-image")?;
    let source_assets = match list_assets(&service, &source_id) {
        HostResponse::ProjectAssets(entries) => entries,
        other => panic!("source asset list failed: {other:?}"),
    };
    assert_eq!(source_assets.len(), 1);
    assert_eq!(
        source_assets[0].reference.purpose,
        AssetReferencePurpose::Editing
    );
    assert_eq!(
        source_assets[0].reference.access_scope,
        AssetAccessScope::Workspace
    );

    let fork = service.handle(HostRequest::ForkProject(ForkProjectRequest {
        workspace_id: workspace_id(),
        source_project_id: source_id.clone(),
        source_revision_id: None,
        project_id: Some(ProjectId::new("copy-fork")?),
        name: Some("Copy fork".to_owned()),
        actor: "test".to_owned(),
    }));
    let forked: ProjectCopyResult = match fork {
        HostResponse::ProjectCopied(result) => result,
        other => panic!("fork failed: {other:?}"),
    };
    let fork_entries = match list_assets(&service, &forked.project.project_id) {
        HostResponse::ProjectAssets(entries) => entries,
        other => panic!("fork asset list failed: {other:?}"),
    };
    assert_eq!(fork_entries.len(), 1);
    assert_eq!(fork_entries[0].reference.asset_id, asset.asset_id);
    assert_eq!(
        fork_entries[0].reference.purpose,
        AssetReferencePurpose::Editing
    );
    assert_ne!(
        fork_entries[0].reference.reference_id,
        source_assets[0].reference.reference_id
    );
    assert_eq!(
        fork_entries[0].reference.project_id,
        forked.project.project_id
    );

    let version = match service.handle(HostRequest::NameRevision(NameRevisionRequest {
        project_id: source_id.clone(),
        revision_id: Some(applied.revision_id.clone()),
        label: "v1".to_owned(),
        actor: "test".to_owned(),
    })) {
        HostResponse::NamedVersion(version) => version,
        other => panic!("name revision failed: {other:?}"),
    };
    let restored_version = service.handle(HostRequest::RestoreNamedVersion(
        RestoreNamedVersionRequest {
            workspace_id: workspace_id(),
            source_project_id: source_id.clone(),
            version_id: version.version_id,
            project_id: Some(ProjectId::new("copy-version")?),
            name: Some("Copy version".to_owned()),
            actor: "test".to_owned(),
        },
    ));
    let restored_version = match restored_version {
        HostResponse::ProjectCopied(result) => result,
        other => panic!("restore named version failed: {other:?}"),
    };
    assert!(matches!(
        list_assets(&service, &restored_version.project.project_id),
        HostResponse::ProjectAssets(entries)
            if entries.len() == 1
                && entries[0].reference.project_id == restored_version.project.project_id
                && entries[0].reference.asset_id == asset.asset_id
    ));

    let backup = match service.handle(HostRequest::CreateProjectBackup(ProjectBackupRequest {
        workspace_id: workspace_id(),
        project_id: source_id.clone(),
        selected_draft_ids: Vec::new(),
        actor: "test".to_owned(),
    })) {
        HostResponse::ProjectBackup(backup) => backup,
        other => panic!("backup failed: {other:?}"),
    };
    assert_eq!(backup.asset_references.len(), 1);
    assert_eq!(backup.asset_references[0].asset_id, asset.asset_id);
    let restored_backup = service.handle(HostRequest::RestoreProjectBackup(Box::new(
        RestoreProjectBackupRequest {
            workspace_id: workspace_id(),
            backup,
            project_id: Some(ProjectId::new("copy-backup")?),
            name: Some("Copy backup".to_owned()),
            actor: "test".to_owned(),
        },
    )));
    assert!(matches!(
        restored_backup,
        HostResponse::ProjectBackupRestored(result)
            if result.asset_references.len() == 1
                && result.asset_references[0].project_id == result.project.project_id
                && result.asset_references[0].asset_id == asset.asset_id
    ));

    let detach_source = service.handle(HostRequest::DetachAsset(DetachAssetRequest {
        workspace_id: workspace_id(),
        project_id: source_id.clone(),
        asset_id: asset.asset_id.clone(),
        content_hash: asset.content_hash.clone(),
        purpose: AssetReferencePurpose::Editing,
        actor: "test".to_owned(),
    }));
    assert!(matches!(
        detach_source,
        HostResponse::AssetDetached(result) if result.removed
    ));
    assert!(matches!(
        list_assets(&service, &source_id),
        HostResponse::ProjectAssets(entries) if entries.is_empty()
    ));
    assert!(matches!(
        list_assets(&service, &forked.project.project_id),
        HostResponse::ProjectAssets(entries) if entries.len() == 1
    ));
    assert!(matches!(
        list_assets(&service, &restored_version.project.project_id),
        HostResponse::ProjectAssets(entries) if entries.len() == 1
    ));
    Ok(())
}
