//! Trusted component-pack registration and instance validation.
//!
//! Content owns immutable pack manifests. Only this application use case
//! registers them, and production writes validate every component instance
//! against the registered manifest instead of trusting client-supplied pack
//! declarations.

use crate::transaction::within_transaction;
use autov_contracts::component::ComponentInstance;
use autov_contracts::component_pack::{ComponentPackManifest, RegisteredComponentPack};
use autov_contracts::composition::Composition;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::PackId;
use autov_contracts::ports::{Repositories, UnitOfWork};
use autov_contracts::project::CompositionCommand;
use std::collections::BTreeMap;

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
        Ok(manifests.into_values().collect())
    })
}

/// Validates every `InstantiateComponent` command against registered packs
/// before a Revision is written.
pub fn validate_component_commands(
    repositories: &mut dyn Repositories,
    commands: &[CompositionCommand],
) -> CoreResult<()> {
    for command in commands {
        let CompositionCommand::InstantiateComponent { instance } = command else {
            continue;
        };
        validate_registered_instance(repositories, instance)?;
    }
    Ok(())
}

/// Validates component instances supplied through project initialisation.
pub fn validate_composition_instances(
    repositories: &mut dyn Repositories,
    composition: &Composition,
) -> CoreResult<()> {
    for instance in &composition.components {
        validate_registered_instance(repositories, instance)?;
    }
    Ok(())
}

fn validate_registered_instance(
    repositories: &mut dyn Repositories,
    instance: &ComponentInstance,
) -> CoreResult<()> {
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
    pack.manifest.validate_instance(instance)
}
