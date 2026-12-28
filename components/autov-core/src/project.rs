use crate::commands::{
    apply_composition_commands, apply_composition_commands_with_context, AppliedComposition,
};
use crate::component_packs;
use crate::content_library::{copy_revision_asset_references, ensure_asset_reference_usable};
use crate::content_refs::composition_asset_refs;
use crate::ids::{copied_project_id_for, named_version_id_for, revision_id_for};
use crate::transaction::within_transaction;
use autov_contracts::canonical::canonical_hash;
use autov_contracts::component::{ComponentInstance, ComponentSlotValue};
use autov_contracts::component_pack::ComponentPackManifest;
use autov_contracts::composition::{Canvas, Color, Composition, LayerContent};
use autov_contracts::content::{
    AssetKind, AssetRef, AssetRelation, AssetRelationKind, AssetUsage, ContentHash, DatasetSnapshot,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{
    LayerId, NamedVersionId, PackId, ProjectId, RevisionId, SceneId, WorkspaceId,
};
use autov_contracts::job::RemoteOperationState;
use autov_contracts::ports::{BlobStore, Repositories, StoredIdempotency, UnitOfWork};
use autov_contracts::project::{
    validate_idempotency_key, AdoptPreparedArtifactsRequest, AdoptPreparedArtifactsResult,
    ApplyCommandsRequest, ChangedObject, CommandResult, CompositionCommand, CreateProjectRequest,
    ForkProjectRequest, NameRevisionRequest, NamedVersion, PreviewCommandsRequest,
    PreviewCommandsResult, Project, ProjectCopyResult, ProjectCreateResult, ProjectOrigin,
    ProjectOriginKind, ProjectState, RenameProjectRequest, RestoreNamedVersionRequest, Revision,
    RevisionDiff, SetProjectStateRequest, UndoLastCommandRequest, UpdateProjectGoalRequest,
    VideoGoalSpec,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize)]
struct ApplyDigest<'a> {
    project_id: &'a ProjectId,
    actor: &'a str,
    base_revision_id: &'a RevisionId,
    commands: &'a [autov_contracts::project::CompositionCommand],
}

#[derive(Serialize)]
struct AdoptDigest<'a> {
    project_id: &'a ProjectId,
    actor: &'a str,
    base_revision_id: &'a RevisionId,
    artifacts: &'a [autov_contracts::content::ArtifactRef],
    commands: &'a [autov_contracts::project::CompositionCommand],
}

#[derive(Serialize)]
struct PreviewDigest<'a> {
    project_id: &'a ProjectId,
    base_revision_id: &'a RevisionId,
    commands: &'a [CompositionCommand],
}

#[derive(Serialize)]
struct UndoDigest<'a> {
    project_id: &'a ProjectId,
    actor: &'a str,
    base_revision_id: &'a RevisionId,
}

pub fn create_project(
    uow: &mut dyn UnitOfWork,
    request: &CreateProjectRequest,
    now_ms: i64,
) -> CoreResult<ProjectCreateResult> {
    validate_project_name(&request.name)?;
    if request.actor.trim().is_empty() {
        return Err(CoreError::validation("project actor must not be empty"));
    }
    request.goal.validate()?;
    let project_id = match &request.project_id {
        Some(id) => id.clone(),
        None => ProjectId::new(format!("project-{now_ms}"))?,
    };
    let revision_id = revision_id_for(&project_id, 1)?;
    let composition = match &request.initial_composition {
        Some(composition) => {
            composition.validate()?;
            composition.clone()
        }
        None => default_composition(&request.goal)?,
    };
    let project = Project {
        project_id: project_id.clone(),
        workspace_id: request.workspace_id.clone(),
        name: request.name.clone(),
        goal: request.goal.clone(),
        head_revision_id: revision_id.clone(),
        head_revision_number: 1,
        aggregate_version: 1,
        state: ProjectState::Active,
        metadata_version: 1,
        recycled_from_state: None,
        created_at_ms: now_ms,
        updated_at_ms: now_ms,
    };
    let initial_revision = Revision {
        revision_id: revision_id.clone(),
        project_id: project_id.clone(),
        revision_number: 1,
        parent_revision_id: None,
        composition,
        adopted_artifacts: Vec::new(),
        command_digest: None,
        idempotency_key: None,
        pack_document_pins: Vec::new(),
        created_at_ms: now_ms,
        actor: request.actor.clone(),
    };
    within_transaction(uow, |repositories| {
        if repositories.projects().get_project(&project_id)?.is_some() {
            return Err(CoreError::new(
                ErrorCode::AlreadyExists,
                format!("project {project_id} already exists"),
            ));
        }
        component_packs::validate_composition_component_state(
            repositories,
            &initial_revision.composition,
        )?;
        repositories.projects().insert_project(&project)?;
        repositories
            .revisions()
            .insert_revision(&initial_revision)?;
        record_content_usage(
            repositories,
            &initial_revision.composition,
            &initial_revision.composition,
            &project_id,
            &revision_id,
            now_ms,
        )?;
        Ok(ProjectCreateResult {
            project,
            initial_revision,
        })
    })
}

pub fn apply_commands(
    uow: &mut dyn UnitOfWork,
    request: &ApplyCommandsRequest,
    now_ms: i64,
) -> CoreResult<CommandResult> {
    apply_commands_internal(uow, None, request, now_ms)
}

/// Same command use case as `apply_commands`, with the managed blob store
/// available for detach previews that need fixed dataset snapshots.
pub fn apply_commands_with_blobs(
    uow: &mut dyn UnitOfWork,
    blobs: &dyn BlobStore,
    request: &ApplyCommandsRequest,
    now_ms: i64,
) -> CoreResult<CommandResult> {
    apply_commands_internal(uow, Some(blobs), request, now_ms)
}

fn apply_commands_internal(
    uow: &mut dyn UnitOfWork,
    blobs: Option<&dyn BlobStore>,
    request: &ApplyCommandsRequest,
    now_ms: i64,
) -> CoreResult<CommandResult> {
    request.validate_envelope()?;
    if request.actor.trim().is_empty() {
        return Err(CoreError::validation("command actor must not be empty"));
    }
    let digest = ContentHash::new(canonical_hash(&ApplyDigest {
        project_id: &request.project_id,
        actor: &request.actor,
        base_revision_id: &request.base_revision_id,
        commands: &request.commands,
    })?)?;
    let detach_context = if request
        .commands
        .iter()
        .any(|command| matches!(command, CompositionCommand::DetachComponent { .. }))
    {
        Some(resolve_detach_command_context(
            uow,
            blobs,
            &request.project_id,
            &request.base_revision_id,
            &request.commands,
        )?)
    } else {
        None
    };
    within_transaction(uow, |repositories| {
        apply_commands_in_repositories(repositories, blobs, request, now_ms, digest, detach_context)
    })
}

fn apply_commands_in_repositories(
    repositories: &mut dyn Repositories,
    _blobs: Option<&dyn BlobStore>,
    request: &ApplyCommandsRequest,
    now_ms: i64,
    digest: ContentHash,
    detach_context: Option<DetachCommandContext>,
) -> CoreResult<CommandResult> {
    let project = repositories
        .projects()
        .get_project(&request.project_id)?
        .ok_or_else(|| CoreError::not_found(format!("project {} not found", request.project_id)))?;
    let existing_idempotency = repositories.idempotency().get(
        &request.project_id,
        &request.actor,
        &request.idempotency_key,
    )?;
    let base_revision = repositories
        .revisions()
        .get_revision(&request.base_revision_id)?
        .ok_or_else(|| {
            CoreError::not_found(format!(
                "base revision {} not found",
                request.base_revision_id
            ))
        })?;
    if base_revision.project_id != request.project_id {
        return Err(CoreError::validation(
            "base revision belongs to a different project",
        ));
    }
    if let Some(record) = existing_idempotency {
        if record.request_digest != digest {
            return Err(CoreError::idempotency_conflict(
                "idempotency key was reused with different command parameters",
            ));
        }
        let replay = apply_command_batch(
            &base_revision.composition,
            &request.commands,
            detach_context.as_ref(),
        )?;
        let revision = repositories
            .revisions()
            .get_revision(&record.revision_id)?
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::Internal,
                    "idempotency record references a missing revision",
                )
            })?;
        return Ok(CommandResult {
            project_id: request.project_id.clone(),
            revision_id: record.revision_id,
            revision_number: revision.revision_number,
            parent_revision_id: request.base_revision_id.clone(),
            command_digest: digest,
            changed_objects: replay.changed_objects,
        });
    }

    ensure_project_writable(&project)?;
    if project.head_revision_id != request.base_revision_id {
        return Err(CoreError::revision_conflict(format!(
            "base revision {} is not project head {}",
            request.base_revision_id, project.head_revision_id
        )));
    }

    let applied = apply_command_batch(
        &base_revision.composition,
        &request.commands,
        detach_context.as_ref(),
    )?;
    component_packs::validate_composition_component_state(repositories, &applied.composition)?;
    validate_composition_asset_usability(repositories, &request.project_id, &applied.composition)?;
    component_packs::validate_component_edit_changes(
        repositories,
        &base_revision.composition,
        &applied.composition,
    )?;
    let new_revision_number = base_revision.revision_number.saturating_add(1);
    let new_revision_id = revision_id_for(&request.project_id, new_revision_number)?;
    let new_revision = Revision {
        revision_id: new_revision_id.clone(),
        project_id: request.project_id.clone(),
        revision_number: new_revision_number,
        parent_revision_id: Some(request.base_revision_id.clone()),
        composition: applied.composition,
        adopted_artifacts: base_revision.adopted_artifacts.clone(),
        command_digest: Some(digest.clone()),
        idempotency_key: Some(request.idempotency_key.clone()),
        pack_document_pins: Vec::new(),
        created_at_ms: now_ms,
        actor: request.actor.clone(),
    };
    repositories.revisions().insert_revision(&new_revision)?;
    record_content_usage(
        repositories,
        &base_revision.composition,
        &new_revision.composition,
        &request.project_id,
        &new_revision_id,
        now_ms,
    )?;
    let updated = repositories.projects().update_head_cas(
        &request.project_id,
        &request.base_revision_id,
        project.aggregate_version,
        &new_revision_id,
        new_revision_number,
        now_ms,
    )?;
    if !updated {
        return Err(CoreError::revision_conflict(
            "project head changed during command commit",
        ));
    }
    repositories.idempotency().insert(&StoredIdempotency {
        project_id: request.project_id.clone(),
        actor: request.actor.clone(),
        idempotency_key: request.idempotency_key.clone(),
        request_digest: digest.clone(),
        revision_id: new_revision_id.clone(),
        created_at_ms: now_ms,
    })?;
    Ok(CommandResult {
        project_id: request.project_id.clone(),
        revision_id: new_revision_id,
        revision_number: new_revision_number,
        parent_revision_id: request.base_revision_id.clone(),
        command_digest: digest,
        changed_objects: applied.changed_objects,
    })
}

pub(crate) fn apply_commands_in_current_transaction(
    repositories: &mut dyn Repositories,
    request: &ApplyCommandsRequest,
    now_ms: i64,
) -> CoreResult<CommandResult> {
    request.validate_envelope()?;
    if request.actor.trim().is_empty() {
        return Err(CoreError::validation("command actor must not be empty"));
    }
    if request
        .commands
        .iter()
        .any(|command| matches!(command, CompositionCommand::DetachComponent { .. }))
    {
        return Err(CoreError::validation(
            "detach commands are not allowed in an analysis adoption transaction",
        ));
    }
    let digest = ContentHash::new(canonical_hash(&ApplyDigest {
        project_id: &request.project_id,
        actor: &request.actor,
        base_revision_id: &request.base_revision_id,
        commands: &request.commands,
    })?)?;
    apply_commands_in_repositories(repositories, None, request, now_ms, digest, None)
}

pub fn preview_commands(
    uow: &mut dyn UnitOfWork,
    request: &PreviewCommandsRequest,
) -> CoreResult<PreviewCommandsResult> {
    preview_commands_internal(uow, None, request)
}

pub fn preview_commands_with_blobs(
    uow: &mut dyn UnitOfWork,
    blobs: &dyn BlobStore,
    request: &PreviewCommandsRequest,
) -> CoreResult<PreviewCommandsResult> {
    preview_commands_internal(uow, Some(blobs), request)
}

fn preview_commands_internal(
    uow: &mut dyn UnitOfWork,
    blobs: Option<&dyn BlobStore>,
    request: &PreviewCommandsRequest,
) -> CoreResult<PreviewCommandsResult> {
    if request.commands.is_empty() {
        return Err(CoreError::validation(
            "a command batch must contain at least one command",
        ));
    }
    let digest = ContentHash::new(canonical_hash(&PreviewDigest {
        project_id: &request.project_id,
        base_revision_id: &request.base_revision_id,
        commands: &request.commands,
    })?)?;
    let detach_context = if request
        .commands
        .iter()
        .any(|command| matches!(command, CompositionCommand::DetachComponent { .. }))
    {
        Some(resolve_detach_command_context(
            uow,
            blobs,
            &request.project_id,
            &request.base_revision_id,
            &request.commands,
        )?)
    } else {
        None
    };
    within_transaction(uow, |repositories| {
        repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        let base_revision = repositories
            .revisions()
            .get_revision(&request.base_revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "base revision {} not found",
                    request.base_revision_id
                ))
            })?;
        if base_revision.project_id != request.project_id {
            return Err(CoreError::validation(
                "base revision belongs to a different project",
            ));
        }
        let applied = apply_command_batch(
            &base_revision.composition,
            &request.commands,
            detach_context.as_ref(),
        )?;
        component_packs::validate_composition_component_state(repositories, &applied.composition)?;
        validate_composition_asset_usability(
            repositories,
            &request.project_id,
            &applied.composition,
        )?;
        component_packs::validate_component_edit_changes(
            repositories,
            &base_revision.composition,
            &applied.composition,
        )?;
        let before_hash = ContentHash::new(canonical_hash(&base_revision.composition)?)?;
        let after_hash = ContentHash::new(canonical_hash(&applied.composition)?)?;
        Ok(PreviewCommandsResult {
            project_id: request.project_id.clone(),
            base_revision_id: request.base_revision_id.clone(),
            command_digest: digest,
            diff: RevisionDiff {
                base_revision_id: request.base_revision_id.clone(),
                before_hash,
                after_hash,
                changed_objects: applied.changed_objects,
            },
        })
    })
}

pub fn undo_last_command(
    uow: &mut dyn UnitOfWork,
    request: &UndoLastCommandRequest,
    now_ms: i64,
) -> CoreResult<CommandResult> {
    validate_idempotency_key(&request.idempotency_key)?;
    if request.actor.trim().is_empty() {
        return Err(CoreError::validation("undo actor must not be empty"));
    }
    let digest = ContentHash::new(canonical_hash(&UndoDigest {
        project_id: &request.project_id,
        actor: &request.actor,
        base_revision_id: &request.base_revision_id,
    })?)?;
    let changed_objects = vec![ChangedObject {
        kind: "composition".to_owned(),
        id: request.project_id.as_str().to_owned(),
    }];
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        if let Some(record) = repositories.idempotency().get(
            &request.project_id,
            &request.actor,
            &request.idempotency_key,
        )? {
            if record.request_digest != digest {
                return Err(CoreError::idempotency_conflict(
                    "idempotency key was reused with different undo parameters",
                ));
            }
            let revision = repositories
                .revisions()
                .get_revision(&record.revision_id)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::Internal,
                        "idempotency record references a missing revision",
                    )
                })?;
            return Ok(CommandResult {
                project_id: request.project_id.clone(),
                revision_id: record.revision_id,
                revision_number: revision.revision_number,
                parent_revision_id: request.base_revision_id.clone(),
                command_digest: digest,
                changed_objects,
            });
        }
        ensure_project_writable(&project)?;
        if project.head_revision_id != request.base_revision_id {
            return Err(CoreError::revision_conflict(format!(
                "base revision {} is not project head {}",
                request.base_revision_id, project.head_revision_id
            )));
        }
        let base_revision = repositories
            .revisions()
            .get_revision(&request.base_revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "base revision {} not found",
                    request.base_revision_id
                ))
            })?;
        if base_revision.project_id != request.project_id {
            return Err(CoreError::validation(
                "base revision belongs to a different project",
            ));
        }
        let parent_revision_id = base_revision.parent_revision_id.clone().ok_or_else(|| {
            CoreError::validation("the initial revision has no previous revision to undo")
        })?;
        let parent_revision = repositories
            .revisions()
            .get_revision(&parent_revision_id)?
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::MissingInput,
                    format!("parent revision {parent_revision_id} is missing"),
                )
            })?;
        if parent_revision.project_id != request.project_id {
            return Err(CoreError::validation(
                "parent revision belongs to a different project",
            ));
        }
        let new_revision_number = base_revision.revision_number.saturating_add(1);
        let new_revision_id = revision_id_for(&request.project_id, new_revision_number)?;
        let new_revision = Revision {
            revision_id: new_revision_id.clone(),
            project_id: request.project_id.clone(),
            revision_number: new_revision_number,
            parent_revision_id: Some(request.base_revision_id.clone()),
            composition: parent_revision.composition,
            adopted_artifacts: base_revision.adopted_artifacts.clone(),
            command_digest: Some(digest.clone()),
            idempotency_key: Some(request.idempotency_key.clone()),
            pack_document_pins: Vec::new(),
            created_at_ms: now_ms,
            actor: request.actor.clone(),
        };
        repositories.revisions().insert_revision(&new_revision)?;
        record_content_usage(
            repositories,
            &base_revision.composition,
            &new_revision.composition,
            &request.project_id,
            &new_revision_id,
            now_ms,
        )?;
        let updated = repositories.projects().update_head_cas(
            &request.project_id,
            &request.base_revision_id,
            project.aggregate_version,
            &new_revision_id,
            new_revision_number,
            now_ms,
        )?;
        if !updated {
            return Err(CoreError::revision_conflict(
                "project head changed during undo commit",
            ));
        }
        repositories.idempotency().insert(&StoredIdempotency {
            project_id: request.project_id.clone(),
            actor: request.actor.clone(),
            idempotency_key: request.idempotency_key.clone(),
            request_digest: digest.clone(),
            revision_id: new_revision_id.clone(),
            created_at_ms: now_ms,
        })?;
        Ok(CommandResult {
            project_id: request.project_id.clone(),
            revision_id: new_revision_id,
            revision_number: new_revision_number,
            parent_revision_id: request.base_revision_id.clone(),
            command_digest: digest,
            changed_objects,
        })
    })
}

pub(crate) struct DetachCommandContext {
    packs: Vec<ComponentPackManifest>,
    datasets: BTreeMap<ContentHash, DatasetSnapshot>,
}

pub(crate) fn apply_command_batch(
    base: &Composition,
    commands: &[CompositionCommand],
    context: Option<&DetachCommandContext>,
) -> CoreResult<AppliedComposition> {
    match context {
        Some(context) => apply_composition_commands_with_context(
            base,
            commands,
            &context.packs,
            &context.datasets,
        ),
        None => apply_composition_commands(base, commands),
    }
}

pub(crate) fn resolve_detach_command_context(
    uow: &mut dyn UnitOfWork,
    blobs: Option<&dyn BlobStore>,
    project_id: &ProjectId,
    base_revision_id: &RevisionId,
    commands: &[CompositionCommand],
) -> CoreResult<DetachCommandContext> {
    let (pins, data_refs) = within_transaction(uow, |repositories| {
        let base = repositories
            .revisions()
            .get_revision(base_revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("base revision {base_revision_id} not found"))
            })?;
        if &base.project_id != project_id {
            return Err(CoreError::validation(
                "base revision belongs to a different project",
            ));
        }
        let mut pins = BTreeSet::new();
        let mut data_refs = BTreeSet::new();
        for instance in &base.composition.components {
            pins.insert((instance.pack_id.clone(), instance.pack_version.clone()));
            if let Some(data_ref) = &instance.data_ref {
                data_refs.insert((data_ref.asset_id.clone(), data_ref.content_hash.clone()));
            }
        }
        for command in commands {
            match command {
                CompositionCommand::InstantiateComponent { instance } => {
                    pins.insert((instance.pack_id.clone(), instance.pack_version.clone()));
                    if let Some(data_ref) = &instance.data_ref {
                        data_refs
                            .insert((data_ref.asset_id.clone(), data_ref.content_hash.clone()));
                    }
                }
                CompositionCommand::SetComponentDataRef {
                    data_ref: Some(data_ref),
                    ..
                } => {
                    data_refs.insert((data_ref.asset_id.clone(), data_ref.content_hash.clone()));
                }
                _ => {}
            }
        }
        Ok((pins, data_refs))
    })?;
    let pins = pins.into_iter().collect::<Vec<(PackId, String)>>();
    let packs = component_packs::manifests_for_pins(uow, &pins)?;
    let data_refs = data_refs
        .into_iter()
        .map(|(asset_id, content_hash)| AssetRef {
            asset_id,
            content_hash,
        })
        .collect::<Vec<_>>();
    let datasets = if data_refs.is_empty() {
        BTreeMap::new()
    } else {
        let blobs = blobs.ok_or_else(|| {
            CoreError::new(
                ErrorCode::MissingInput,
                "component detach with a dataset binding requires the managed blob store",
            )
            .with_stage("composition.component")
            .with_details(serde_json::json!({
                "reason": "component_dataset_blob_store_missing",
            }))
        })?;
        component_packs::resolve_dataset_snapshots(uow, blobs, &data_refs)?
    };
    Ok(DetachCommandContext { packs, datasets })
}

pub fn adopt_prepared_artifacts(
    uow: &mut dyn UnitOfWork,
    request: &AdoptPreparedArtifactsRequest,
    now_ms: i64,
) -> CoreResult<AdoptPreparedArtifactsResult> {
    validate_idempotency_key(&request.idempotency_key)?;
    if request.actor.trim().is_empty() {
        return Err(CoreError::validation("adoption actor must not be empty"));
    }
    if request.artifacts.is_empty() && request.commands.is_empty() {
        return Err(CoreError::validation(
            "adoption must include at least one artifact or command",
        ));
    }
    if request
        .commands
        .iter()
        .any(|command| matches!(command, CompositionCommand::DetachComponent { .. }))
    {
        return Err(CoreError::validation(
            "DetachComponent must be submitted through ApplyCommands, not artifact adoption",
        )
        .with_stage("project.adopt")
        .with_details(serde_json::json!({
            "reason": "detach_requires_apply_commands",
        })));
    }
    let digest = ContentHash::new(canonical_hash(&AdoptDigest {
        project_id: &request.project_id,
        actor: &request.actor,
        base_revision_id: &request.base_revision_id,
        artifacts: &request.artifacts,
        commands: &request.commands,
    })?)?;
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        let base_revision = repositories
            .revisions()
            .get_revision(&request.base_revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "base revision {} not found",
                    request.base_revision_id
                ))
            })?;
        if base_revision.project_id != request.project_id {
            return Err(CoreError::validation(
                "base revision belongs to a different project",
            ));
        }
        let applied = apply_composition_commands(&base_revision.composition, &request.commands)?;
        component_packs::validate_composition_component_state(repositories, &applied.composition)?;
        validate_composition_asset_usability(
            repositories,
            &request.project_id,
            &applied.composition,
        )?;
        component_packs::validate_component_edit_changes(
            repositories,
            &base_revision.composition,
            &applied.composition,
        )?;
        for artifact in &request.artifacts {
            let stored = repositories
                .content()
                .get_artifact(&artifact.artifact_id)?
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "prepared artifact {} not found",
                        artifact.artifact_id
                    ))
                })?;
            if stored.content_hash != artifact.content_hash {
                return Err(CoreError::validation(format!(
                    "prepared artifact {} hash mismatch",
                    artifact.artifact_id
                )));
            }
        }

        if let Some(record) = repositories.idempotency().get(
            &request.project_id,
            &request.actor,
            &request.idempotency_key,
        )? {
            if record.request_digest != digest {
                return Err(CoreError::idempotency_conflict(
                    "idempotency key was reused with different adoption parameters",
                ));
            }
            let revision = repositories
                .revisions()
                .get_revision(&record.revision_id)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::Internal,
                        "idempotency record references a missing revision",
                    )
                })?;
            let current = repositories
                .projects()
                .get_project(&request.project_id)?
                .ok_or_else(|| {
                    CoreError::new(ErrorCode::Internal, "project vanished during transaction")
                })?;
            return Ok(AdoptPreparedArtifactsResult {
                project: current,
                revision,
                changed_objects: applied.changed_objects,
            });
        }

        ensure_project_writable(&project)?;
        if project.head_revision_id != request.base_revision_id {
            return Err(CoreError::revision_conflict(format!(
                "base revision {} is not project head {}",
                request.base_revision_id, project.head_revision_id
            )));
        }
        let mut adopted_artifacts = base_revision.adopted_artifacts.clone();
        for artifact in &request.artifacts {
            if let Some(existing) = adopted_artifacts
                .iter()
                .find(|existing| existing.artifact_id == artifact.artifact_id)
            {
                if existing.content_hash != artifact.content_hash {
                    return Err(CoreError::validation(
                        "the same artifact id was adopted with a different hash",
                    ));
                }
            } else {
                adopted_artifacts.push(artifact.clone());
            }
        }
        let new_revision_number = base_revision.revision_number.saturating_add(1);
        let new_revision_id = revision_id_for(&request.project_id, new_revision_number)?;
        let new_revision = Revision {
            revision_id: new_revision_id.clone(),
            project_id: request.project_id.clone(),
            revision_number: new_revision_number,
            parent_revision_id: Some(request.base_revision_id.clone()),
            composition: applied.composition,
            adopted_artifacts,
            command_digest: Some(digest.clone()),
            idempotency_key: Some(request.idempotency_key.clone()),
            pack_document_pins: Vec::new(),
            created_at_ms: now_ms,
            actor: request.actor.clone(),
        };
        repositories.revisions().insert_revision(&new_revision)?;
        record_content_usage(
            repositories,
            &base_revision.composition,
            &new_revision.composition,
            &request.project_id,
            &new_revision_id,
            now_ms,
        )?;
        let updated = repositories.projects().update_head_cas(
            &request.project_id,
            &request.base_revision_id,
            project.aggregate_version,
            &new_revision_id,
            new_revision_number,
            now_ms,
        )?;
        if !updated {
            return Err(CoreError::revision_conflict(
                "project head changed during adoption commit",
            ));
        }
        repositories.idempotency().insert(&StoredIdempotency {
            project_id: request.project_id.clone(),
            actor: request.actor.clone(),
            idempotency_key: request.idempotency_key.clone(),
            request_digest: digest.clone(),
            revision_id: new_revision_id.clone(),
            created_at_ms: now_ms,
        })?;
        let updated_project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::new(ErrorCode::Internal, "project missing after head update")
            })?;
        Ok(AdoptPreparedArtifactsResult {
            project: updated_project,
            revision: new_revision,
            changed_objects: applied.changed_objects,
        })
    })
}

pub fn get_project(
    uow: &mut dyn UnitOfWork,
    project_id: &ProjectId,
) -> CoreResult<Option<Project>> {
    within_transaction(uow, |repositories| {
        repositories.projects().get_project(project_id)
    })
}

pub fn list_projects(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
) -> CoreResult<Vec<Project>> {
    within_transaction(uow, |repositories| {
        repositories.projects().list_projects(workspace_id)
    })
}

pub fn rename_project(
    uow: &mut dyn UnitOfWork,
    request: &RenameProjectRequest,
    now_ms: i64,
) -> CoreResult<Project> {
    validate_project_name(&request.name)?;
    validate_actor(&request.actor)?;
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        ensure_expected_metadata_version(&project, request.expected_metadata_version)?;
        ensure_project_writable(&project)?;
        let updated = repositories.projects().update_metadata_cas(
            &request.project_id,
            request.expected_metadata_version,
            &request.name,
            project.state,
            project.recycled_from_state,
            now_ms,
        )?;
        if !updated {
            return Err(metadata_conflict(
                &request.project_id,
                request.expected_metadata_version,
            ));
        }
        repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::new(ErrorCode::Internal, "project missing after metadata update")
                    .with_stage("project.metadata")
            })
    })
}

pub fn update_project_goal(
    uow: &mut dyn UnitOfWork,
    request: &UpdateProjectGoalRequest,
    now_ms: i64,
) -> CoreResult<Project> {
    validate_actor(&request.actor)?;
    request.goal.validate()?;
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        ensure_expected_metadata_version(&project, request.expected_metadata_version)?;
        ensure_project_writable(&project)?;
        let updated = repositories.projects().update_goal_cas(
            &request.project_id,
            request.expected_metadata_version,
            &request.goal,
            now_ms,
        )?;
        if !updated {
            return Err(metadata_conflict(
                &request.project_id,
                request.expected_metadata_version,
            ));
        }
        repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::new(ErrorCode::Internal, "project missing after goal update")
                    .with_stage("project.goal")
            })
    })
}

pub fn set_project_state(
    uow: &mut dyn UnitOfWork,
    request: &SetProjectStateRequest,
    now_ms: i64,
) -> CoreResult<Project> {
    validate_actor(&request.actor)?;
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        ensure_expected_metadata_version(&project, request.expected_metadata_version)?;
        if project.state == request.target_state {
            return Ok(project);
        }
        let allowed = matches!(
            (project.state, request.target_state),
            (
                ProjectState::Active,
                ProjectState::Archived | ProjectState::Recycled
            ) | (
                ProjectState::Archived,
                ProjectState::Active | ProjectState::Recycled
            ) | (ProjectState::Recycled, ProjectState::Active)
        );
        if !allowed {
            return Err(CoreError::validation(format!(
                "project state transition {:?} -> {:?} is not allowed",
                project.state, request.target_state
            ))
            .with_details(serde_json::json!({
                "reason": "invalid_project_state_transition",
                "project_id": request.project_id.as_str(),
                "from": project.state,
                "to": request.target_state,
            })));
        }
        if request.target_state == ProjectState::Recycled
            && project_has_busy_work(repositories, &request.project_id)?
        {
            return Err(CoreError::new(
                ErrorCode::ProjectBusy,
                format!(
                    "project {} has active jobs or unknown remote operations",
                    request.project_id
                ),
            )
            .with_stage("project.state"));
        }
        if request.target_state == ProjectState::Active {
            validate_project_restore_references(repositories, &project)?;
        }
        let recycled_from_state = if request.target_state == ProjectState::Recycled {
            Some(project.state)
        } else {
            None
        };
        let updated = repositories.projects().update_metadata_cas(
            &request.project_id,
            request.expected_metadata_version,
            &project.name,
            request.target_state,
            recycled_from_state,
            now_ms,
        )?;
        if !updated {
            return Err(metadata_conflict(
                &request.project_id,
                request.expected_metadata_version,
            ));
        }
        repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::new(ErrorCode::Internal, "project missing after state update")
                    .with_stage("project.state")
            })
    })
}

pub fn name_revision(
    uow: &mut dyn UnitOfWork,
    request: &NameRevisionRequest,
    now_ms: i64,
) -> CoreResult<NamedVersion> {
    validate_actor(&request.actor)?;
    validate_named_version_label(&request.label)?;
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        ensure_project_writable(&project)?;
        let revision_id = request
            .revision_id
            .clone()
            .unwrap_or_else(|| project.head_revision_id.clone());
        let revision = repositories
            .revisions()
            .get_revision(&revision_id)?
            .ok_or_else(|| CoreError::not_found(format!("revision {revision_id} not found")))?;
        if revision.project_id != project.project_id {
            return Err(CoreError::validation(
                "named version revision belongs to a different project",
            ));
        }
        let version_id = named_version_id_for(
            &project.project_id,
            &revision_id,
            &request.label,
            &request.actor,
            now_ms,
        )?;
        if repositories
            .projects()
            .get_named_version(&version_id)?
            .is_some()
        {
            return Err(CoreError::new(
                ErrorCode::AlreadyExists,
                format!("named version {version_id} already exists"),
            ));
        }
        let version = NamedVersion {
            version_id,
            project_id: project.project_id,
            revision_id,
            label: request.label.clone(),
            created_by: request.actor.clone(),
            created_at_ms: now_ms,
        };
        repositories.projects().insert_named_version(&version)?;
        Ok(version)
    })
}

pub fn fork_project(
    uow: &mut dyn UnitOfWork,
    request: &ForkProjectRequest,
    now_ms: i64,
) -> CoreResult<ProjectCopyResult> {
    validate_actor(&request.actor)?;
    within_transaction(uow, |repositories| {
        let source_project = repositories
            .projects()
            .get_project(&request.source_project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "source project {} not found",
                    request.source_project_id
                ))
            })?;
        if source_project.workspace_id != request.workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "source project belongs to a different workspace",
            ));
        }
        let source_revision_id = request
            .source_revision_id
            .clone()
            .unwrap_or_else(|| source_project.head_revision_id.clone());
        let source_revision = repositories
            .revisions()
            .get_revision(&source_revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("source revision {source_revision_id} not found"))
            })?;
        copy_project_from_revision(
            repositories,
            &CopyProjectInput {
                source_project: &source_project,
                source_revision: &source_revision,
                requested_project_id: request.project_id.as_ref(),
                requested_name: request.name.as_deref(),
                actor: &request.actor,
                source_kind: ProjectOriginKind::Copy,
                source_named_version_id: None,
                now_ms,
            },
        )
    })
}

pub fn restore_named_version(
    uow: &mut dyn UnitOfWork,
    request: &RestoreNamedVersionRequest,
    now_ms: i64,
) -> CoreResult<ProjectCopyResult> {
    validate_actor(&request.actor)?;
    within_transaction(uow, |repositories| {
        let source_project = repositories
            .projects()
            .get_project(&request.source_project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "source project {} not found",
                    request.source_project_id
                ))
            })?;
        if source_project.workspace_id != request.workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "source project belongs to a different workspace",
            ));
        }
        let named_version = repositories
            .projects()
            .get_named_version(&request.version_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("named version {} not found", request.version_id))
            })?;
        if named_version.project_id != source_project.project_id {
            return Err(CoreError::validation(
                "named version belongs to a different project",
            ));
        }
        let source_revision = repositories
            .revisions()
            .get_revision(&named_version.revision_id)?
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::MissingInput,
                    format!(
                        "named version revision {} is missing",
                        named_version.revision_id
                    ),
                )
            })?;
        copy_project_from_revision(
            repositories,
            &CopyProjectInput {
                source_project: &source_project,
                source_revision: &source_revision,
                requested_project_id: request.project_id.as_ref(),
                requested_name: request.name.as_deref(),
                actor: &request.actor,
                source_kind: ProjectOriginKind::NamedVersion,
                source_named_version_id: Some(&named_version.version_id),
                now_ms,
            },
        )
    })
}

pub fn get_project_origin(
    uow: &mut dyn UnitOfWork,
    project_id: &ProjectId,
) -> CoreResult<Option<ProjectOrigin>> {
    within_transaction(uow, |repositories| {
        repositories.projects().get_origin(project_id)
    })
}

pub fn get_named_version(
    uow: &mut dyn UnitOfWork,
    version_id: &NamedVersionId,
) -> CoreResult<Option<NamedVersion>> {
    within_transaction(uow, |repositories| {
        repositories.projects().get_named_version(version_id)
    })
}

pub fn list_named_versions(
    uow: &mut dyn UnitOfWork,
    project_id: &ProjectId,
) -> CoreResult<Vec<NamedVersion>> {
    within_transaction(uow, |repositories| {
        repositories.projects().list_named_versions(project_id)
    })
}

pub fn get_revision(
    uow: &mut dyn UnitOfWork,
    revision_id: &RevisionId,
) -> CoreResult<Option<Revision>> {
    within_transaction(uow, |repositories| {
        repositories.revisions().get_revision(revision_id)
    })
}

const MAX_PROJECT_NAME_BYTES: usize = 256;
const MAX_NAMED_VERSION_LABEL_BYTES: usize = 256;

pub(crate) fn validate_project_name(name: &str) -> CoreResult<()> {
    if name.trim().is_empty() {
        return Err(CoreError::validation("project name must not be empty"));
    }
    if name.len() > MAX_PROJECT_NAME_BYTES {
        return Err(CoreError::validation(
            "project name must not exceed 256 bytes",
        ));
    }
    if name.chars().any(char::is_control) {
        return Err(CoreError::validation(
            "project name must not contain control characters",
        ));
    }
    Ok(())
}

fn validate_actor(actor: &str) -> CoreResult<()> {
    if actor.trim().is_empty() {
        return Err(CoreError::validation("project actor must not be empty"));
    }
    Ok(())
}

fn validate_named_version_label(label: &str) -> CoreResult<()> {
    if label.trim().is_empty() {
        return Err(CoreError::validation(
            "named version label must not be empty",
        ));
    }
    if label.len() > MAX_NAMED_VERSION_LABEL_BYTES {
        return Err(CoreError::validation(
            "named version label must not exceed 256 bytes",
        ));
    }
    if label.chars().any(char::is_control) {
        return Err(CoreError::validation(
            "named version label must not contain control characters",
        ));
    }
    Ok(())
}

fn metadata_conflict(project_id: &ProjectId, expected_metadata_version: u64) -> CoreError {
    CoreError::new(
        ErrorCode::ProjectMetadataConflict,
        format!(
            "project {project_id} metadata version does not match expected version {expected_metadata_version}"
        ),
    )
    .with_stage("project.metadata")
}

fn ensure_expected_metadata_version(
    project: &Project,
    expected_metadata_version: u64,
) -> CoreResult<()> {
    if project.metadata_version == expected_metadata_version {
        Ok(())
    } else {
        Err(metadata_conflict(
            &project.project_id,
            expected_metadata_version,
        ))
    }
}

pub(crate) fn ensure_project_writable(project: &Project) -> CoreResult<()> {
    if project.state.is_writable() {
        Ok(())
    } else {
        Err(CoreError::new(
            ErrorCode::ProjectReadOnly,
            format!(
                "project {} is {:?} and read-only",
                project.project_id, project.state
            ),
        )
        .with_stage("project.state"))
    }
}

fn project_has_busy_work(
    repositories: &mut dyn Repositories,
    project_id: &ProjectId,
) -> CoreResult<bool> {
    for job in repositories.jobs().list_jobs()? {
        let plan = repositories
            .plans()
            .get_plan(&job.plan_id)?
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::Internal,
                    "job references a missing plan while checking project state",
                )
                .with_stage("project.busy")
            })?;
        if plan.contract.scope.project_id() != Some(project_id) {
            continue;
        }
        if !job.state.is_terminal() {
            return Ok(true);
        }
        for operation in repositories
            .jobs()
            .list_remote_operations_for_job(&job.job_id)?
        {
            if operation.state == RemoteOperationState::Unknown {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn validate_project_restore_references(
    repositories: &mut dyn Repositories,
    project: &Project,
) -> CoreResult<()> {
    let head = repositories
        .revisions()
        .get_revision(&project.head_revision_id)?
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::MissingInput,
                format!(
                    "project head revision {} is missing",
                    project.head_revision_id
                ),
            )
            .with_stage("project.restore")
        })?;
    if head.project_id != project.project_id {
        return Err(CoreError::validation(
            "project head revision belongs to a different project",
        ));
    }
    component_packs::validate_composition_component_state(repositories, &head.composition)?;
    validate_composition_asset_references(repositories, &head.composition)?;
    Ok(())
}

fn validate_composition_asset_references(
    repositories: &mut dyn Repositories,
    composition: &Composition,
) -> CoreResult<()> {
    for scene in &composition.scenes {
        for layer in &scene.layers {
            if let LayerContent::Image(image) = &layer.content {
                validate_asset_reference(repositories, &image.asset, false)?;
            }
        }
    }
    for component in &composition.components {
        if let Some(data_ref) = &component.data_ref {
            validate_asset_reference(repositories, data_ref, true)?;
        }
        for value in component.slot_values.values() {
            if let ComponentSlotValue::Asset { asset } = value {
                validate_asset_reference(repositories, asset, false)?;
            }
        }
    }
    Ok(())
}

fn validate_composition_asset_usability(
    repositories: &mut dyn Repositories,
    project_id: &ProjectId,
    composition: &Composition,
) -> CoreResult<()> {
    for asset in composition_asset_refs(composition) {
        ensure_asset_reference_usable(repositories, project_id, &asset)?;
    }
    Ok(())
}

fn validate_asset_reference(
    repositories: &mut dyn Repositories,
    asset: &AssetRef,
    require_dataset: bool,
) -> CoreResult<()> {
    let stored = repositories
        .content()
        .get_asset(&asset.asset_id)?
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::MissingInput,
                format!("referenced asset {} is missing", asset.asset_id),
            )
            .with_stage("project.references")
        })?;
    if stored.content_hash != asset.content_hash {
        return Err(CoreError::validation(format!(
            "referenced asset {} hash mismatch",
            asset.asset_id
        )));
    }
    if require_dataset && stored.kind != AssetKind::DatasetAsset {
        return Err(CoreError::validation(format!(
            "component data_ref {} must reference a DatasetAsset snapshot",
            asset.asset_id
        )));
    }
    Ok(())
}

struct CopyProjectInput<'a> {
    source_project: &'a Project,
    source_revision: &'a Revision,
    requested_project_id: Option<&'a ProjectId>,
    requested_name: Option<&'a str>,
    actor: &'a str,
    source_kind: ProjectOriginKind,
    source_named_version_id: Option<&'a NamedVersionId>,
    now_ms: i64,
}

fn copy_project_from_revision(
    repositories: &mut dyn Repositories,
    input: &CopyProjectInput<'_>,
) -> CoreResult<ProjectCopyResult> {
    let source_project = input.source_project;
    let source_revision = input.source_revision;
    let requested_project_id = input.requested_project_id;
    let requested_name = input.requested_name;
    let actor = input.actor;
    let source_kind = input.source_kind;
    let source_named_version_id = input.source_named_version_id;
    let now_ms = input.now_ms;
    if source_revision.project_id != source_project.project_id {
        return Err(CoreError::validation(
            "source revision belongs to a different project",
        ));
    }
    let project_id = match requested_project_id {
        Some(project_id) => project_id.clone(),
        None => copied_project_id_for(
            &source_project.project_id,
            &source_revision.revision_id,
            actor,
            now_ms,
        )?,
    };
    if repositories.projects().get_project(&project_id)?.is_some() {
        return Err(CoreError::new(
            ErrorCode::AlreadyExists,
            format!("project {project_id} already exists"),
        ));
    }
    let name = requested_name
        .unwrap_or(source_project.name.as_str())
        .to_owned();
    validate_project_name(&name)?;
    component_packs::validate_composition_component_state(
        repositories,
        &source_revision.composition,
    )?;
    validate_composition_asset_references(repositories, &source_revision.composition)?;

    let revision_id = revision_id_for(&project_id, 1)?;
    let project = Project {
        project_id: project_id.clone(),
        workspace_id: source_project.workspace_id.clone(),
        name,
        goal: source_project.goal.clone(),
        head_revision_id: revision_id.clone(),
        head_revision_number: 1,
        aggregate_version: 1,
        state: ProjectState::Active,
        metadata_version: 1,
        recycled_from_state: None,
        created_at_ms: now_ms,
        updated_at_ms: now_ms,
    };
    let initial_revision = Revision {
        revision_id: revision_id.clone(),
        project_id: project_id.clone(),
        revision_number: 1,
        parent_revision_id: None,
        composition: source_revision.composition.clone(),
        adopted_artifacts: source_revision.adopted_artifacts.clone(),
        command_digest: None,
        idempotency_key: None,
        pack_document_pins: Vec::new(),
        created_at_ms: now_ms,
        actor: actor.to_owned(),
    };
    let origin = ProjectOrigin {
        project_id: project_id.clone(),
        source_project_id: source_project.project_id.clone(),
        source_revision_id: source_revision.revision_id.clone(),
        source_kind,
        source_named_version_id: source_named_version_id.cloned(),
        created_at_ms: now_ms,
    };
    repositories.projects().insert_project(&project)?;
    copy_revision_asset_references(
        repositories,
        &source_project.workspace_id,
        &source_project.project_id,
        &project_id,
        &source_revision.composition,
        actor,
        now_ms,
    )?;
    repositories
        .revisions()
        .insert_revision(&initial_revision)?;
    record_content_usage(
        repositories,
        &initial_revision.composition,
        &initial_revision.composition,
        &project_id,
        &revision_id,
        now_ms,
    )?;
    repositories.projects().insert_origin(&origin)?;
    Ok(ProjectCopyResult {
        project,
        initial_revision,
        origin,
    })
}

pub(crate) fn record_content_usage(
    repositories: &mut dyn Repositories,
    base: &Composition,
    new: &Composition,
    project_id: &ProjectId,
    revision_id: &RevisionId,
    now_ms: i64,
) -> CoreResult<()> {
    let usage_context = ComponentUsageContext {
        project_id,
        revision_id,
        now_ms,
    };
    for scene in &new.scenes {
        for layer in &scene.layers {
            let LayerContent::Image(image) = &layer.content else {
                continue;
            };
            let stored = repositories
                .content()
                .get_asset(&image.asset.asset_id)?
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "image layer {} references missing asset {}",
                        layer.id, image.asset.asset_id
                    ))
                })?;
            if stored.content_hash != image.asset.content_hash {
                return Err(CoreError::validation(format!(
                    "image layer {} asset {} hash mismatch",
                    layer.id, image.asset.asset_id
                )));
            }
            repositories.content().insert_asset_usage(&AssetUsage {
                usage_id: format!(
                    "usage-{}-{}-{}",
                    revision_id.as_str(),
                    scene.id.as_str(),
                    layer.id.as_str()
                ),
                asset_id: image.asset.asset_id.clone(),
                content_hash: image.asset.content_hash.clone(),
                representation_id: None,
                purpose: "image_layer".to_owned(),
                project_id: Some(project_id.clone()),
                revision_id: Some(revision_id.clone()),
                created_at_ms: now_ms,
            })?;
            if let Some(previous) = image_asset(base, &scene.id, &layer.id) {
                if previous.asset_id != image.asset.asset_id
                    || previous.content_hash != image.asset.content_hash
                {
                    let previous_stored = repositories
                        .content()
                        .get_asset(&previous.asset_id)?
                        .ok_or_else(|| {
                            CoreError::not_found(format!(
                                "image layer {} previously referenced missing asset {}",
                                layer.id, previous.asset_id
                            ))
                        })?;
                    if previous_stored.content_hash != previous.content_hash {
                        return Err(CoreError::validation(format!(
                            "image layer {} previous asset {} hash mismatch",
                            layer.id, previous.asset_id
                        )));
                    }
                    repositories
                        .content()
                        .insert_asset_relation(&AssetRelation {
                            relation_id: format!(
                                "rebind-{}-{}-{}",
                                revision_id.as_str(),
                                scene.id.as_str(),
                                layer.id.as_str()
                            ),
                            from_asset_id: previous.asset_id.clone(),
                            from_content_hash: previous.content_hash.clone(),
                            to_asset_id: image.asset.asset_id.clone(),
                            to_content_hash: image.asset.content_hash.clone(),
                            relation_kind: AssetRelationKind::ReboundFrom,
                            project_id: Some(project_id.clone()),
                            revision_id: Some(revision_id.clone()),
                            created_at_ms: now_ms,
                        })?;
                }
            }
        }
    }
    for component in &new.components {
        if let Some(data_ref) = &component.data_ref {
            record_component_asset_usage(
                repositories,
                component,
                data_ref,
                "data",
                "component_data",
                true,
                &usage_context,
            )?;
        }
        for (slot_name, value) in &component.slot_values {
            let ComponentSlotValue::Asset { asset } = value else {
                continue;
            };
            record_component_asset_usage(
                repositories,
                component,
                asset,
                &format!("slot-{slot_name}"),
                "component_slot",
                false,
                &usage_context,
            )?;
        }
    }
    Ok(())
}

struct ComponentUsageContext<'a> {
    project_id: &'a ProjectId,
    revision_id: &'a RevisionId,
    now_ms: i64,
}

fn record_component_asset_usage(
    repositories: &mut dyn Repositories,
    component: &ComponentInstance,
    asset: &AssetRef,
    usage_suffix: &str,
    purpose: &str,
    require_dataset: bool,
    context: &ComponentUsageContext<'_>,
) -> CoreResult<()> {
    let stored = repositories
        .content()
        .get_asset(&asset.asset_id)?
        .ok_or_else(|| {
            CoreError::not_found(format!(
                "component instance {} references missing asset {}",
                component.instance_id, asset.asset_id
            ))
            .with_stage("component.assets")
        })?;
    if stored.content_hash != asset.content_hash {
        return Err(CoreError::validation(format!(
            "component instance {} asset {} hash mismatch",
            component.instance_id, asset.asset_id
        ))
        .with_stage("component.assets"));
    }
    if require_dataset && stored.kind != AssetKind::DatasetAsset {
        return Err(CoreError::validation(format!(
            "component instance {} data_ref {} must reference a DatasetAsset snapshot",
            component.instance_id, asset.asset_id
        ))
        .with_stage("component.assets"));
    }
    repositories.content().insert_asset_usage(&AssetUsage {
        usage_id: format!(
            "usage-{}-component-{}-{}",
            context.revision_id.as_str(),
            component.instance_id.as_str(),
            usage_suffix
        ),
        asset_id: asset.asset_id.clone(),
        content_hash: asset.content_hash.clone(),
        representation_id: None,
        purpose: purpose.to_owned(),
        project_id: Some(context.project_id.clone()),
        revision_id: Some(context.revision_id.clone()),
        created_at_ms: context.now_ms,
    })?;
    Ok(())
}

fn image_asset<'a>(
    composition: &'a Composition,
    scene_id: &SceneId,
    layer_id: &LayerId,
) -> Option<&'a AssetRef> {
    composition
        .scenes
        .iter()
        .find(|scene| &scene.id == scene_id)?
        .layers
        .iter()
        .find(|layer| &layer.id == layer_id)
        .and_then(|layer| match &layer.content {
            LayerContent::Image(image) => Some(&image.asset),
            _ => None,
        })
}

fn default_composition(goal: &VideoGoalSpec) -> CoreResult<Composition> {
    let width = goal.target_width.unwrap_or(1920);
    let height = goal.target_height.unwrap_or(1080);
    let canvas = Canvas::new(width, height, Color::opaque(0, 0, 0))?;
    Composition::empty(canvas)
}
