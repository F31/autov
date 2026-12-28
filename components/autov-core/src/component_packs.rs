//! Trusted component-pack registration and instance validation.
//!
//! Content owns immutable pack manifests. Only this application use case
//! registers them, and production writes validate every component instance
//! against the registered manifest instead of trusting client-supplied pack
//! declarations.

use crate::transaction::within_transaction;
use autov_contracts::component_pack::{ComponentPackManifest, RegisteredComponentPack};
use autov_contracts::composition::{Composition, LockedProperty};
use autov_contracts::content::{
    AssetKind, AssetRef, ContentHash, DatasetSnapshot, MAX_DATASET_SNAPSHOT_BYTES,
};
use autov_contracts::editability::ComponentEditOperation;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::PackId;
use autov_contracts::pack_lifecycle::{
    transition_capability_pack_lifecycle, CapabilityPackLifecycleState,
};
use autov_contracts::ports::{BlobStore, Repositories, UnitOfWork};
use std::collections::{BTreeMap, BTreeSet};

/// Registers one reviewed pack manifest. Re-registering identical content is
/// idempotent; changing content under an existing pack version is rejected.
pub fn register_component_pack(
    uow: &mut dyn UnitOfWork,
    manifest: ComponentPackManifest,
    review_ref: &str,
    now_ms: i64,
) -> CoreResult<RegisteredComponentPack> {
    let record = RegisteredComponentPack::new(manifest, review_ref, now_ms)?;
    let pack_id = record.manifest.pack_id.clone();
    let version = record.manifest.version.clone();
    let content_hash = record.content_hash.clone();
    let mut registered = None;
    within_transaction(uow, |repositories| {
        if let Some(existing) = repositories
            .content()
            .get_component_pack(&pack_id, &version)?
        {
            if existing.content_hash != content_hash {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!(
                        "component pack {pack_id}@{version} is already registered with different content"
                    ),
                )
                .with_stage("component.pack")
                .with_details(serde_json::json!({
                    "reason": "pack_version_conflict",
                    "pack_id": pack_id.as_str(),
                    "version": version,
                })));
            }
            registered = Some(existing);
            return Ok(());
        }
        repositories.content().insert_component_pack(&record)?;
        registered = Some(record.clone());
        Ok(())
    })?;
    registered.ok_or_else(|| {
        CoreError::new(
            ErrorCode::Internal,
            "component pack registration produced no record",
        )
        .with_stage("component.pack")
    })
}

pub fn get_component_pack(
    uow: &mut dyn UnitOfWork,
    pack_id: &PackId,
    version: &str,
) -> CoreResult<Option<RegisteredComponentPack>> {
    within_transaction(uow, |repositories| {
        repositories.content().get_component_pack(pack_id, version)
    })
}

pub fn list_component_packs(uow: &mut dyn UnitOfWork) -> CoreResult<Vec<RegisteredComponentPack>> {
    within_transaction(uow, |repositories| {
        repositories.content().list_component_packs()
    })
}

pub fn transition_component_pack_lifecycle(
    uow: &mut dyn UnitOfWork,
    pack_id: &PackId,
    version: &str,
    next: CapabilityPackLifecycleState,
    now_ms: i64,
) -> CoreResult<RegisteredComponentPack> {
    if now_ms <= 0 {
        return Err(CoreError::validation(
            "component pack lifecycle time must be positive",
        ));
    }
    within_transaction(uow, |repositories| {
        let mut pack = repositories
            .content()
            .get_component_pack(pack_id, version)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "component pack {pack_id}@{version} is not registered"
                ))
            })?;
        if now_ms < pack.lifecycle_updated_at_ms {
            return Err(CoreError::validation(
                "component pack lifecycle time must not go backwards",
            ));
        }
        pack.lifecycle_state = transition_capability_pack_lifecycle(pack.lifecycle_state, next)?;
        pack.lifecycle_updated_at_ms = now_ms;
        repositories
            .content()
            .update_component_pack_lifecycle(&pack)?;
        Ok(pack)
    })
}

fn ensure_component_pack_enabled(pack: &RegisteredComponentPack) -> CoreResult<()> {
    if pack.lifecycle_state == CapabilityPackLifecycleState::Enabled {
        return Ok(());
    }
    Err(CoreError::new(
        ErrorCode::MissingInput,
        format!(
            "component pack {}@{} is {}; re-render requires enabling the pack",
            pack.manifest.pack_id,
            pack.manifest.version,
            pack.lifecycle_state.as_str()
        ),
    )
    .with_stage("component.pack")
    .with_details(serde_json::json!({
        "reason": "component_pack_not_enabled",
        "pack_id": pack.manifest.pack_id.as_str(),
        "version": pack.manifest.version,
        "state": pack.lifecycle_state.as_str(),
    })))
}

/// Loads registered manifests for a set of pinned pack id/version pairs.
pub fn manifests_for_pins(
    uow: &mut dyn UnitOfWork,
    pins: &[(PackId, String)],
) -> CoreResult<Vec<ComponentPackManifest>> {
    within_transaction(uow, |repositories| {
        let mut manifests = BTreeMap::new();
        for (pack_id, version) in pins {
            let key = (pack_id.clone(), version.clone());
            if manifests.contains_key(&key) {
                continue;
            }
            let pack = repositories
                .content()
                .get_component_pack(pack_id, version)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::MissingInput,
                        format!(
                            "component pack {}@{} is not registered in this workspace",
                            pack_id, version
                        ),
                    )
                    .with_stage("component.pack")
                    .with_details(serde_json::json!({
                        "reason": "component_pack_not_registered",
                        "pack_id": pack_id.as_str(),
                        "version": version,
                    }))
                })?;
            ensure_component_pack_enabled(&pack)?;
            manifests.insert(key, pack.manifest);
        }
        Ok(manifests.into_values().collect())
    })
}

/// Resolves pinned dataset references through managed blobs. Asset identity,
/// hash, kind and production representation are checked before a snapshot is
/// returned to a pure compiler/command context.
pub fn resolve_dataset_snapshots(
    uow: &mut dyn UnitOfWork,
    blobs: &dyn BlobStore,
    data_refs: &[AssetRef],
) -> CoreResult<BTreeMap<ContentHash, DatasetSnapshot>> {
    if data_refs.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut hashes = BTreeSet::new();
    within_transaction(uow, |repositories| {
        for data_ref in data_refs {
            let asset = repositories
                .content()
                .get_asset(&data_ref.asset_id)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::MissingInput,
                        format!("component dataset asset {} is missing", data_ref.asset_id),
                    )
                    .with_stage("component.dataset")
                    .with_details(serde_json::json!({
                        "reason": "component_dataset_asset_missing",
                        "asset_id": data_ref.asset_id.as_str(),
                    }))
                })?;
            if asset.kind != AssetKind::DatasetAsset {
                return Err(CoreError::validation(format!(
                    "component dataset asset {} must be a DatasetAsset",
                    data_ref.asset_id
                ))
                .with_stage("component.dataset")
                .with_details(serde_json::json!({
                    "reason": "component_dataset_asset_kind",
                    "asset_id": data_ref.asset_id.as_str(),
                })));
            }
            if asset.content_hash != data_ref.content_hash {
                return Err(CoreError::validation(format!(
                    "component dataset asset {} hash does not match its data_ref",
                    data_ref.asset_id
                ))
                .with_stage("component.dataset")
                .with_details(serde_json::json!({
                    "reason": "component_dataset_asset_hash",
                    "asset_id": data_ref.asset_id.as_str(),
                })));
            }
            let representations = repositories
                .content()
                .list_representations(&data_ref.asset_id)?;
            let production_ready = representations.iter().any(|representation| {
                representation
                    .representation_kind
                    .production_input_allowed()
                    && representation.content_hash == data_ref.content_hash
            });
            if !production_ready {
                return Err(CoreError::validation(format!(
                    "component dataset {} requires an Original or Mezzanine representation",
                    data_ref.asset_id
                ))
                .with_stage("component.dataset")
                .with_details(serde_json::json!({
                    "reason": "component_dataset_representation",
                    "asset_id": data_ref.asset_id.as_str(),
                })));
            }
            hashes.insert(data_ref.content_hash.clone());
        }
        Ok(())
    })?;
    let mut datasets = BTreeMap::new();
    for hash in hashes {
        let bytes = blobs.read(&hash, MAX_DATASET_SNAPSHOT_BYTES)?;
        let snapshot: DatasetSnapshot = serde_json::from_slice(&bytes).map_err(|error| {
            CoreError::new(
                ErrorCode::ValidationFailed,
                format!(
                    "component dataset snapshot {} is not valid JSON: {error}",
                    hash.as_str()
                ),
            )
            .with_stage("component.dataset")
            .with_details(serde_json::json!({
                "reason": "dataset_snapshot_invalid",
                "content_hash": hash.as_str(),
            }))
        })?;
        snapshot.validate().map_err(|error| {
            CoreError::new(
                error.code,
                format!(
                    "component dataset snapshot {} is invalid: {}",
                    hash.as_str(),
                    error.message
                ),
            )
            .with_stage("component.dataset")
            .with_details(
                error
                    .details
                    .unwrap_or_else(|| serde_json::json!({ "reason": "dataset_snapshot_invalid" })),
            )
        })?;
        datasets.insert(hash, snapshot);
    }
    Ok(datasets)
}

/// Resolves the unique registered manifests pinned by one composition. The
/// result is sorted by Pack id/version for deterministic compiler input.
pub fn manifests_for_composition(
    uow: &mut dyn UnitOfWork,
    composition: &Composition,
) -> CoreResult<Vec<ComponentPackManifest>> {
    if composition.components.is_empty() {
        return Ok(Vec::new());
    }
    within_transaction(uow, |repositories| {
        let mut manifests = BTreeMap::new();
        for instance in &composition.components {
            let key = (instance.pack_id.clone(), instance.pack_version.clone());
            if manifests.contains_key(&key) {
                continue;
            }
            let pack = repositories
                .content()
                .get_component_pack(&instance.pack_id, &instance.pack_version)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::MissingInput,
                        format!(
                            "component pack {}@{} is not registered in this workspace",
                            instance.pack_id, instance.pack_version
                        ),
                    )
                    .with_stage("component.pack")
                    .with_details(serde_json::json!({
                        "reason": "component_pack_not_registered",
                        "pack_id": instance.pack_id.as_str(),
                        "version": instance.pack_version,
                    }))
                })?;
            ensure_component_pack_enabled(&pack)?;
            pack.manifest.validate_instance(instance)?;
            manifests.insert(key, pack.manifest);
        }
        validate_component_locks(&manifests, composition)?;
        Ok(manifests.into_values().collect())
    })
}

/// Validates every component instance and component-scoped manual lock in a
/// composition against registered packs. Runs after pure command application,
/// so batches can instantiate then edit the same component.
pub fn validate_composition_component_state(
    repositories: &mut dyn Repositories,
    composition: &Composition,
) -> CoreResult<()> {
    let mut manifests = BTreeMap::new();
    for instance in &composition.components {
        let key = (instance.pack_id.clone(), instance.pack_version.clone());
        if !manifests.contains_key(&key) {
            let pack = repositories
                .content()
                .get_component_pack(&instance.pack_id, &instance.pack_version)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::MissingInput,
                        format!(
                            "component pack {}@{} is not registered in this workspace",
                            instance.pack_id, instance.pack_version
                        ),
                    )
                    .with_stage("component.pack")
                    .with_details(serde_json::json!({
                        "reason": "component_pack_not_registered",
                        "pack_id": instance.pack_id.as_str(),
                        "version": instance.pack_version,
                    }))
                })?;
            ensure_component_pack_enabled(&pack)?;
            manifests.insert(key.clone(), pack.manifest);
        }
        let manifest = manifests.get(&key).ok_or_else(|| {
            CoreError::new(
                ErrorCode::Internal,
                "component pack manifest vanished during validation",
            )
            .with_stage("component.pack")
        })?;
        manifest.validate_instance(instance)?;
    }
    validate_component_locks(&manifests, composition)?;
    validate_component_override_locks(&manifests, composition)?;
    Ok(())
}

/// Validates editability operations for slot/data changes and rejects slot
/// updates that would be masked by a manual subobject override.
pub fn validate_component_edit_changes(
    repositories: &mut dyn Repositories,
    base: &Composition,
    new: &Composition,
) -> CoreResult<()> {
    let mut manifests = BTreeMap::new();
    for component in &new.components {
        let Some(previous) = base.component(&component.instance_id) else {
            continue;
        };
        let key = (component.pack_id.clone(), component.pack_version.clone());
        if !manifests.contains_key(&key) {
            let pack = repositories
                .content()
                .get_component_pack(&component.pack_id, &component.pack_version)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::MissingInput,
                        format!(
                            "component pack {}@{} is not registered in this workspace",
                            component.pack_id, component.pack_version
                        ),
                    )
                    .with_stage("component.edit")
                    .with_details(serde_json::json!({
                        "reason": "component_pack_not_registered",
                        "pack_id": component.pack_id.as_str(),
                        "version": component.pack_version,
                    }))
                })?;
            ensure_component_pack_enabled(&pack)?;
            manifests.insert(key.clone(), pack.manifest);
        }
        let manifest = manifests.get(&key).ok_or_else(|| {
            CoreError::new(
                ErrorCode::Internal,
                "component pack manifest vanished during edit validation",
            )
            .with_stage("component.edit")
        })?;
        let definition = manifest.component(&component.component_id).ok_or_else(|| {
            CoreError::new(
                ErrorCode::NotFound,
                format!(
                    "component {} is not declared by pack {}@{}",
                    component.component_id, manifest.pack_id, manifest.version
                ),
            )
            .with_stage("component.edit")
        })?;
        let editability = definition.effective_editability();
        if previous.style_override != component.style_override
            && !editability.has_operation(ComponentEditOperation::SetStyleOverride)
        {
            return Err(edit_operation_error(
                &component.instance_id,
                "set_style_override",
            ));
        }
        if previous.animation_intent != component.animation_intent
            && !editability.has_operation(ComponentEditOperation::SetAnimationIntent)
        {
            return Err(edit_operation_error(
                &component.instance_id,
                "set_animation_intent",
            ));
        }
        let slot_values_changed = previous.slot_values != component.slot_values;
        if slot_values_changed {
            if !editability.has_operation(ComponentEditOperation::SetSlot) {
                return Err(edit_operation_error(&component.instance_id, "set_slot"));
            }
            let changed_slots = previous
                .slot_values
                .keys()
                .chain(component.slot_values.keys())
                .filter(|slot| previous.slot_values.get(*slot) != component.slot_values.get(*slot))
                .cloned()
                .collect::<BTreeSet<_>>();
            for (subobject_id, manual) in &component.manual_override {
                for property in manual.properties() {
                    for slot in &changed_slots {
                        if definition.override_uses_slot(subobject_id, property, slot) {
                            return Err(CoreError::validation(format!(
                                "component instance {} slot {:?} drives overridden subobject {:?} property {:?}",
                                component.instance_id, slot, subobject_id, property
                            ))
                            .with_stage("component.edit")
                            .with_details(serde_json::json!({
                                "reason": "component_slot_overridden",
                                "instance_id": component.instance_id.as_str(),
                                "slot": slot,
                                "subobject_id": subobject_id,
                                "property": property.as_str(),
                                "source": "manual_override",
                            })));
                        }
                    }
                }
            }
            if let Some(style_id) = &component.style_override {
                if let Some(style) = definition.style_definition(style_id) {
                    for (subobject_id, style_override) in &style.overrides {
                        for property in style_override.properties() {
                            for slot in &changed_slots {
                                if definition.override_uses_slot(subobject_id, property, slot) {
                                    return Err(CoreError::validation(format!(
                                        "component instance {} slot {:?} drives styled subobject {:?} property {:?}",
                                        component.instance_id, slot, subobject_id, property
                                    ))
                                    .with_stage("component.edit")
                                    .with_details(serde_json::json!({
                                        "reason": "component_slot_overridden",
                                        "instance_id": component.instance_id.as_str(),
                                        "slot": slot,
                                        "subobject_id": subobject_id,
                                        "property": property.as_str(),
                                        "source": "style_override",
                                    })));
                                }
                            }
                        }
                    }
                }
            }
        }
        if previous.data_ref != component.data_ref
            && !editability.has_operation(ComponentEditOperation::SetDataRef)
        {
            return Err(edit_operation_error(&component.instance_id, "set_data_ref"));
        }
    }
    Ok(())
}

fn edit_operation_error(
    instance_id: &autov_contracts::ids::ComponentInstanceId,
    operation: &str,
) -> CoreError {
    CoreError::validation(format!(
        "component instance {instance_id} does not declare edit operation {operation}"
    ))
    .with_stage("component.edit")
    .with_details(serde_json::json!({
        "reason": "component_edit_operation_not_declared",
        "instance_id": instance_id.as_str(),
        "operation": operation,
    }))
}

fn validate_component_override_locks(
    manifests: &BTreeMap<(PackId, String), ComponentPackManifest>,
    composition: &Composition,
) -> CoreResult<()> {
    for lock in &composition.manual_locks {
        if lock.property != LockedProperty::ComponentSlot {
            continue;
        }
        let Some(instance_id) = lock.component_instance_id.as_ref() else {
            continue;
        };
        let Some(slot_name) = lock.slot_name.as_deref() else {
            continue;
        };
        let Some(instance) = composition.component(instance_id) else {
            continue;
        };
        if instance.manual_override.is_empty() && instance.style_override.is_none() {
            continue;
        }
        let key = (instance.pack_id.clone(), instance.pack_version.clone());
        let manifest = manifests.get(&key).ok_or_else(|| {
            CoreError::new(
                ErrorCode::Internal,
                "component pack manifest vanished during override lock validation",
            )
            .with_stage("component.pack")
        })?;
        let definition = manifest.component(&instance.component_id).ok_or_else(|| {
            CoreError::new(
                ErrorCode::NotFound,
                format!(
                    "component {} is not declared by pack {}@{}",
                    instance.component_id, manifest.pack_id, manifest.version
                ),
            )
            .with_stage("component.pack")
        })?;
        for (subobject_id, manual) in &instance.manual_override {
            for property in manual.properties() {
                if definition.override_uses_slot(subobject_id, property, slot_name) {
                    return Err(CoreError::validation(format!(
                        "component instance {instance_id} slot {slot_name:?} is locked while subobject {subobject_id:?} property {:?} is manually overridden",
                        property
                    ))
                    .with_stage("component.edit")
                    .with_details(serde_json::json!({
                        "reason": "component_override_locked_slot",
                        "instance_id": instance_id.as_str(),
                        "slot": slot_name,
                        "subobject_id": subobject_id,
                        "property": property.as_str(),
                        "source": "manual_override",
                    })));
                }
            }
        }
        if let Some(style_id) = &instance.style_override {
            if let Some(style) = definition.style_definition(style_id) {
                for (subobject_id, style_override) in &style.overrides {
                    for property in style_override.properties() {
                        if definition.override_uses_slot(subobject_id, property, slot_name) {
                            return Err(CoreError::validation(format!(
                                "component instance {instance_id} slot {slot_name:?} is locked while subobject {subobject_id:?} property {:?} is styled",
                                property
                            ))
                            .with_stage("component.edit")
                            .with_details(serde_json::json!({
                                "reason": "component_override_locked_slot",
                                "instance_id": instance_id.as_str(),
                                "slot": slot_name,
                                "subobject_id": subobject_id,
                                "property": property.as_str(),
                                "source": "style_override",
                            })));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn validate_component_locks(
    manifests: &BTreeMap<(PackId, String), ComponentPackManifest>,
    composition: &Composition,
) -> CoreResult<()> {
    for lock in &composition.manual_locks {
        if !matches!(
            lock.property,
            LockedProperty::ComponentSlot | LockedProperty::ComponentOverride
        ) {
            continue;
        }
        let Some(instance_id) = lock.component_instance_id.as_ref() else {
            continue;
        };
        let instance = composition.component(instance_id).ok_or_else(|| {
            CoreError::new(
                ErrorCode::ValidationFailed,
                format!("component lock references unknown instance {instance_id}"),
            )
            .with_stage("component.pack")
        })?;
        let manifest = manifests
            .get(&(instance.pack_id.clone(), instance.pack_version.clone()))
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::Internal,
                    "component pack manifest vanished during lock validation",
                )
                .with_stage("component.pack")
            })?;
        let component = manifest.component(&instance.component_id).ok_or_else(|| {
            CoreError::new(
                ErrorCode::NotFound,
                format!(
                    "component {} is not declared by pack {}@{}",
                    instance.component_id, manifest.pack_id, manifest.version
                ),
            )
            .with_stage("component.pack")
        })?;
        if lock.property == LockedProperty::ComponentSlot {
            let Some(slot_name) = lock.slot_name.as_deref() else {
                continue;
            };
            if !component.slots.iter().any(|slot| slot.name == slot_name) {
                return Err(CoreError::new(
                    ErrorCode::ValidationFailed,
                    format!(
                        "component slot manual lock references unknown slot {slot_name:?} for component {}",
                        instance.component_id
                    ),
                )
                .with_stage("component.pack")
                .with_details(serde_json::json!({
                    "reason": "unknown_slot",
                    "slot": slot_name,
                    "instance_id": instance.instance_id.as_str(),
                })));
            }
        } else {
            let Some(subobject_id) = lock.subobject_id.as_deref() else {
                continue;
            };
            let Some(property) = lock.override_property else {
                continue;
            };
            match component.manual_override_support(subobject_id, property) {
                None => {
                    return Err(CoreError::validation(format!(
                        "component override manual lock targets non-static subobject {subobject_id:?} for component {}",
                        instance.component_id
                    ))
                    .with_stage("component.pack")
                    .with_details(serde_json::json!({
                        "reason": "component_override_target_not_static_layer",
                        "instance_id": instance.instance_id.as_str(),
                        "subobject_id": subobject_id,
                        "property": property.as_str(),
                    })));
                }
                Some(false) => {
                    return Err(CoreError::validation(format!(
                        "component override manual lock targets unsupported property {:?} for subobject {subobject_id:?}",
                        property
                    ))
                    .with_stage("component.pack")
                    .with_details(serde_json::json!({
                        "reason": "component_override_property_unsupported",
                        "instance_id": instance.instance_id.as_str(),
                        "subobject_id": subobject_id,
                        "property": property.as_str(),
                    })));
                }
                Some(true) => {}
            }
            if !component
                .effective_editability()
                .has_operation(property.edit_operation())
            {
                return Err(CoreError::validation(format!(
                    "component {} does not declare edit operation {:?} for override lock target",
                    instance.component_id,
                    property.edit_operation()
                ))
                .with_stage("component.pack")
                .with_details(serde_json::json!({
                    "reason": "component_override_not_declared",
                    "instance_id": instance.instance_id.as_str(),
                    "subobject_id": subobject_id,
                    "property": property.as_str(),
                })));
            }
            if component.override_animated(
                instance.animation_intent.as_deref(),
                subobject_id,
                property,
            ) {
                return Err(CoreError::validation(format!(
                    "component override manual lock targets animated property {:?} of subobject {subobject_id:?}",
                    property
                ))
                .with_stage("component.pack")
                .with_details(serde_json::json!({
                    "reason": "component_override_animated_property",
                    "instance_id": instance.instance_id.as_str(),
                    "subobject_id": subobject_id,
                    "property": property.as_str(),
                })));
            }
        }
    }
    Ok(())
}
