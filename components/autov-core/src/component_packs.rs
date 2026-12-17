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
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::PackId;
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
    Ok(())
}

fn validate_component_locks(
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
    }
    Ok(())
}
