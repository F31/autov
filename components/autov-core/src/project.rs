use crate::commands::{
    apply_composition_commands, apply_composition_commands_with_context, AppliedComposition,
};
use crate::component_packs;
use crate::ids::revision_id_for;
use crate::transaction::within_transaction;
use autov_contracts::canonical::canonical_hash;
use autov_contracts::component::{ComponentInstance, ComponentSlotValue};
use autov_contracts::component_pack::ComponentPackManifest;
use autov_contracts::composition::{Canvas, Color, Composition, LayerContent};
use autov_contracts::content::{
    AssetKind, AssetRef, AssetRelation, AssetRelationKind, AssetUsage, ContentHash, DatasetSnapshot,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{LayerId, PackId, ProjectId, RevisionId, SceneId, WorkspaceId};
use autov_contracts::ports::{BlobStore, Repositories, StoredIdempotency, UnitOfWork};
use autov_contracts::project::{
    validate_idempotency_key, AdoptPreparedArtifactsRequest, AdoptPreparedArtifactsResult,
    ApplyCommandsRequest, CommandResult, CompositionCommand, CreateProjectRequest, Project,
    ProjectCreateResult, Revision, VideoGoalSpec,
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

pub fn create_project(
    uow: &mut dyn UnitOfWork,
    request: &CreateProjectRequest,
    now_ms: i64,
) -> CoreResult<ProjectCreateResult> {
    if request.name.trim().is_empty() {
        return Err(CoreError::validation("project name must not be empty"));
    }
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
            let composition = composition.clone().migrate_to_current()?;
            composition.validate()?;
            composition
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
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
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
    })
}

struct DetachCommandContext {
    packs: Vec<ComponentPackManifest>,
    datasets: BTreeMap<ContentHash, DatasetSnapshot>,
}

fn apply_command_batch(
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

fn resolve_detach_command_context(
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

pub fn get_revision(
    uow: &mut dyn UnitOfWork,
    revision_id: &RevisionId,
) -> CoreResult<Option<Revision>> {
    within_transaction(uow, |repositories| {
        repositories.revisions().get_revision(revision_id)
    })
}

fn record_content_usage(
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
