//! Pure component detach planning and its application use case.
//!
//! Detach expands one fixed instance with its pinned reviewed pack and
//! resolved dataset snapshots, then materializes the derived layers and
//! animations as native objects in a new Revision. The preview carries an
//! explicit loss report and a hash that a later `DetachComponent` command must
//! match. Nothing is written by the pure planning functions.

use crate::component_expand;
use crate::component_packs;
use crate::project;
use autov_contracts::canonical::canonical_hash;
use autov_contracts::component_detach::{
    ComponentDetachLoss, ComponentDetachLossKind, ComponentDetachPreview,
};
use autov_contracts::component_pack::{ComponentDefinition, ComponentPackManifest};
use autov_contracts::composition::{Composition, Layer, ManualLock};
use autov_contracts::content::{AssetRef, ContentHash, DatasetSnapshot};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{ComponentInstanceId, RevisionId};
use autov_contracts::illustration::IllustrationKind;
use autov_contracts::ports::{BlobStore, UnitOfWork};
use autov_contracts::project::ChangedObject;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Result of applying a confirmed detach to a composition.
#[derive(Debug, Clone, PartialEq)]
pub struct ComponentDetachApplication {
    pub preview: ComponentDetachPreview,
    pub changed_objects: Vec<ChangedObject>,
}

#[derive(Serialize)]
struct DetachPreviewDigest<'a> {
    instance: &'a autov_contracts::component::ComponentInstance,
    layers: &'a [Layer],
    animations: &'a [autov_contracts::composition::Animation],
    removed_manual_locks: &'a [ManualLock],
    illustration: Option<IllustrationKind>,
    losses: &'a [ComponentDetachLoss],
}

/// Builds the immutable preview for detaching one component instance from a
/// composition. The caller supplies the pinned pack manifests and already
/// resolved snapshots; this function reads no storage.
pub fn preview_component_detach(
    composition: &Composition,
    instance_id: &ComponentInstanceId,
    packs: &[ComponentPackManifest],
    datasets: &BTreeMap<ContentHash, DatasetSnapshot>,
) -> CoreResult<ComponentDetachPreview> {
    let instance = composition.component(instance_id).ok_or_else(|| {
        CoreError::new(
            ErrorCode::NotFound,
            format!("component instance {instance_id} was not found"),
        )
        .with_stage("component.detach")
        .with_details(serde_json::json!({
            "reason": "component_instance_not_found",
            "instance_id": instance_id.as_str(),
        }))
    })?;
    let manifest = packs
        .iter()
        .find(|pack| pack.pack_id == instance.pack_id && pack.version == instance.pack_version)
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::MissingInput,
                format!(
                    "component pack {}@{} is not registered",
                    instance.pack_id, instance.pack_version
                ),
            )
            .with_stage("component.detach")
            .with_details(serde_json::json!({
                "reason": "component_pack_not_registered",
                "pack_id": instance.pack_id.as_str(),
                "version": instance.pack_version,
            }))
        })?;
    manifest.validate_instance(instance)?;
    let component = manifest.component(&instance.component_id).ok_or_else(|| {
        CoreError::new(
            ErrorCode::NotFound,
            format!(
                "component {} is not declared by pack {}@{}",
                instance.component_id, manifest.pack_id, manifest.version
            ),
        )
        .with_stage("component.detach")
    })?;

    let mut subset = composition.clone();
    subset
        .components
        .retain(|candidate| &candidate.instance_id == instance_id);
    subset
        .manual_locks
        .retain(|lock| lock.component_instance_id.is_none());
    subset.validate()?;
    let expanded = component_expand::expand_composition(&subset, packs, datasets)?;
    let scene_index = subset
        .scenes
        .iter()
        .position(|scene| scene.id == instance.scene_id)
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::NotFound,
                format!(
                    "component instance {instance_id} references unknown scene {}",
                    instance.scene_id
                ),
            )
            .with_stage("component.detach")
        })?;
    let original_layer_ids = subset.scenes[scene_index]
        .layers
        .iter()
        .map(|layer| layer.id.clone())
        .collect::<BTreeSet<_>>();
    let original_animation_ids = subset.scenes[scene_index]
        .animations
        .iter()
        .map(|animation| animation.id.clone())
        .collect::<BTreeSet<_>>();
    let layers = expanded.composition.scenes[scene_index]
        .layers
        .iter()
        .filter(|layer| !original_layer_ids.contains(&layer.id))
        .cloned()
        .collect::<Vec<_>>();
    let animations = expanded.composition.scenes[scene_index]
        .animations
        .iter()
        .filter(|animation| !original_animation_ids.contains(&animation.id))
        .cloned()
        .collect::<Vec<_>>();
    let removed_manual_locks = composition
        .manual_locks
        .iter()
        .filter(|lock| lock.component_instance_id.as_ref() == Some(instance_id))
        .cloned()
        .collect::<Vec<_>>();
    let illustration = composition.illustration.or(component.illustration);
    let losses = detach_losses(instance, component, &removed_manual_locks);
    let digest = DetachPreviewDigest {
        instance,
        layers: &layers,
        animations: &animations,
        removed_manual_locks: &removed_manual_locks,
        illustration,
        losses: &losses,
    };
    let digest = canonical_hash(&digest).map_err(|error| {
        CoreError::new(
            ErrorCode::Internal,
            format!("could not hash the component detach preview: {error}"),
        )
        .with_stage("component.detach")
    })?;
    let preview_hash = ContentHash::new(digest).map_err(|error| {
        CoreError::new(
            ErrorCode::Internal,
            format!("could not normalize the component detach preview hash: {error}"),
        )
        .with_stage("component.detach")
    })?;
    Ok(ComponentDetachPreview {
        instance: instance.clone(),
        layers,
        animations,
        removed_manual_locks,
        illustration,
        losses,
        preview_hash,
    })
}

/// Applies a confirmed detach to an in-memory composition. The preview hash
/// must match the current fixed state; otherwise the command is rejected.
pub fn detach_component_in_composition(
    composition: &mut Composition,
    instance_id: &ComponentInstanceId,
    preview_hash: &ContentHash,
    packs: &[ComponentPackManifest],
    datasets: &BTreeMap<ContentHash, DatasetSnapshot>,
) -> CoreResult<ComponentDetachApplication> {
    let preview = preview_component_detach(composition, instance_id, packs, datasets)?;
    if &preview.preview_hash != preview_hash {
        return Err(CoreError::validation(
            "component detach preview is stale; regenerate the preview before detaching",
        )
        .with_stage("composition.component")
        .with_details(serde_json::json!({
            "reason": "component_detach_preview_stale",
            "instance_id": instance_id.as_str(),
        })));
    }
    let scene_index = composition
        .scenes
        .iter()
        .position(|scene| scene.id == preview.instance.scene_id)
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::NotFound,
                format!(
                    "component instance {instance_id} references unknown scene {}",
                    preview.instance.scene_id
                ),
            )
            .with_stage("composition.component")
        })?;
    composition
        .components
        .retain(|candidate| &candidate.instance_id != instance_id);
    composition
        .manual_locks
        .retain(|lock| lock.component_instance_id.as_ref() != Some(instance_id));
    composition.illustration = preview.illustration;
    let scene = composition.scenes.get_mut(scene_index).ok_or_else(|| {
        CoreError::new(
            ErrorCode::Internal,
            "component detach scene disappeared during application",
        )
        .with_stage("composition.component")
    })?;
    scene.layers.extend(preview.layers.iter().cloned());
    scene.animations.extend(preview.animations.iter().cloned());

    let mut changed_objects = Vec::new();
    changed_objects.push(ChangedObject {
        kind: "component".to_owned(),
        id: instance_id.to_string(),
    });
    for layer in &preview.layers {
        changed_objects.push(ChangedObject {
            kind: "layer".to_owned(),
            id: layer.id.to_string(),
        });
    }
    for animation in &preview.animations {
        changed_objects.push(ChangedObject {
            kind: "animation".to_owned(),
            id: animation.id.to_string(),
        });
    }
    for lock in &preview.removed_manual_locks {
        changed_objects.push(ChangedObject {
            kind: "manual_lock".to_owned(),
            id: lock.identity_key(),
        });
    }
    Ok(ComponentDetachApplication {
        preview,
        changed_objects,
    })
}

/// Read-only Host use case: resolves a fixed revision, its packs and its
/// dataset snapshots, then returns the detach preview.
pub fn preview_component_detach_for_revision(
    uow: &mut dyn UnitOfWork,
    blobs: &dyn BlobStore,
    revision_id: &RevisionId,
    instance_id: &ComponentInstanceId,
) -> CoreResult<ComponentDetachPreview> {
    let revision = project::get_revision(uow, revision_id)?.ok_or_else(|| {
        CoreError::new(
            ErrorCode::NotFound,
            format!("revision {revision_id} was not found"),
        )
        .with_stage("component.detach")
    })?;
    if revision.composition.component(instance_id).is_none() {
        return Err(CoreError::new(
            ErrorCode::NotFound,
            format!("component instance {instance_id} was not found"),
        )
        .with_stage("component.detach")
        .with_details(serde_json::json!({
            "reason": "component_instance_not_found",
            "instance_id": instance_id.as_str(),
        })));
    }
    let packs = component_packs::manifests_for_composition(uow, &revision.composition)?;
    let data_refs = revision
        .composition
        .component(instance_id)
        .and_then(|instance| instance.data_ref.clone())
        .into_iter()
        .collect::<Vec<AssetRef>>();
    let datasets = component_packs::resolve_dataset_snapshots(uow, blobs, &data_refs)?;
    preview_component_detach(&revision.composition, instance_id, &packs, &datasets)
}

fn detach_losses(
    instance: &autov_contracts::component::ComponentInstance,
    component: &ComponentDefinition,
    removed_manual_locks: &[ManualLock],
) -> Vec<ComponentDetachLoss> {
    let mut losses = Vec::new();
    let mut slot_names = component
        .slots
        .iter()
        .map(|slot| slot.name.clone())
        .collect::<BTreeSet<_>>();
    slot_names.extend(instance.slot_values.keys().cloned());
    if !slot_names.is_empty() {
        losses.push(ComponentDetachLoss {
            kind: ComponentDetachLossKind::SlotParameterization,
            detail: format!(
                "slot parameters [{}] are frozen into native layer properties",
                slot_names.into_iter().collect::<Vec<_>>().join(", ")
            ),
        });
    }
    if let Some(data_ref) = &instance.data_ref {
        losses.push(ComponentDetachLoss {
            kind: ComponentDetachLossKind::DatasetBinding,
            detail: format!(
                "dataset binding {}@{} is frozen; detached layers no longer follow dataset changes",
                data_ref.asset_id,
                data_ref.content_hash.as_str()
            ),
        });
    }
    losses.push(ComponentDetachLoss {
        kind: ComponentDetachLossKind::PackVersionPin,
        detail: format!(
            "pack {}@{} ({}) is no longer tracked by the detached layers",
            instance.pack_id,
            instance.pack_version,
            instance.pack_hash.as_str()
        ),
    });
    losses.push(ComponentDetachLoss {
        kind: ComponentDetachLossKind::StableSubobjectMapping,
        detail: format!(
            "stable subobjects [{}] become native layer IDs; component semantic targets no longer resolve",
            instance.stable_subobject_ids.join(", ")
        ),
    });
    if let Some(editability) = &component.editability {
        if !editability.levels.is_empty() {
            let levels = editability
                .levels
                .iter()
                .map(|level| match level {
                    autov_contracts::editability::EditabilityLevel::E1 => "E1",
                    autov_contracts::editability::EditabilityLevel::E2 => "E2",
                    autov_contracts::editability::EditabilityLevel::E3 => "E3",
                })
                .collect::<Vec<_>>()
                .join(", ");
            losses.push(ComponentDetachLoss {
                kind: ComponentDetachLossKind::EditabilityLevel,
                detail: format!(
                    "component editability levels [{levels}] no longer apply; detached native layers are E3 fixed media"
                ),
            });
        }
    }
    if !removed_manual_locks.is_empty() {
        losses.push(ComponentDetachLoss {
            kind: ComponentDetachLossKind::ComponentManualLocks,
            detail: format!(
                "{} component-scoped manual locks are removed",
                removed_manual_locks.len()
            ),
        });
    }
    if !instance.manual_override.is_empty() {
        losses.push(ComponentDetachLoss {
            kind: ComponentDetachLossKind::ManualOverrides,
            detail: format!(
                "manual overrides for subobjects [{}] were materialized into native layer properties",
                instance
                    .manual_override
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
    }
    if let Some(style_id) = &instance.style_override {
        losses.push(ComponentDetachLoss {
            kind: ComponentDetachLossKind::StyleOverride,
            detail: format!(
                "style override {style_id:?} was materialized into native layer properties"
            ),
        });
    }
    if let Some(intent_id) = &instance.animation_intent {
        losses.push(ComponentDetachLoss {
            kind: ComponentDetachLossKind::AnimationIntent,
            detail: format!(
                "animation intent {intent_id:?} was materialized into native animations"
            ),
        });
    }
    losses
}
