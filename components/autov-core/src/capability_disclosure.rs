//! Adapters that project the current declared capability catalog and registry
//! entries into L0/L1/L2 disclosure contracts. L2 schemas come from the same
//! Rust request contracts used by the providers.

use crate::transaction::within_transaction;
use autov_contracts::capability::{CapabilityId, CapabilityRegistrySnapshot, CapabilitySnapshot};
use autov_contracts::capability_schema::capability_input_schema;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::observation::{
    CapabilityContractRef, CapabilityDisclosure, CapabilityDisclosureBody,
    CapabilityDisclosureLevel, CapabilityDisclosureRequest, CapabilityReviewedRecipe,
    CapabilitySlotSummary, MAX_DISCLOSED_REVIEWED_RECIPES,
};
use autov_contracts::pack_document::PackDocumentKind;
use autov_contracts::pack_lifecycle::CapabilityPackLifecycleState;
use autov_contracts::ports::UnitOfWork;
use std::collections::BTreeMap;

pub fn capability_disclosure(
    declared: &CapabilitySnapshot,
    registry: &CapabilityRegistrySnapshot,
    request: &CapabilityDisclosureRequest,
) -> CoreResult<CapabilityDisclosure> {
    capability_disclosure_with_reviewed_recipes(declared, registry, &[], false, request)
}

/// Builds one disclosure with the reviewed recipe/Slot summary derived from
/// trusted registrations. Only L1 carries the summary; L0 and L2 keep their
/// existing minimal shapes.
pub fn capability_disclosure_with_reviewed_recipes(
    declared: &CapabilitySnapshot,
    registry: &CapabilityRegistrySnapshot,
    reviewed_recipes: &[CapabilityReviewedRecipe],
    reviewed_recipes_truncated: bool,
    request: &CapabilityDisclosureRequest,
) -> CoreResult<CapabilityDisclosure> {
    request.validate()?;
    registry.validate()?;
    let declared_hash = declared.snapshot_hash()?;
    if registry.declared_snapshot_hash != declared_hash {
        return Err(rejected(
            ErrorCode::ValidationFailed,
            "capability registry was built from a different declared catalog",
            "declared_snapshot_mismatch",
        ));
    }
    let descriptor = declared
        .capabilities
        .iter()
        .find(|descriptor| descriptor.capability_id == request.capability_id)
        .ok_or_else(|| {
            rejected(
                ErrorCode::NotFound,
                "requested capability is not declared",
                "capability_not_declared",
            )
        })?;
    let entry = registry
        .entries
        .iter()
        .find(|entry| entry.capability_id == request.capability_id)
        .ok_or_else(|| {
            rejected(
                ErrorCode::NotFound,
                "requested capability has no registry entry",
                "capability_not_registered",
            )
        })?;
    let contract = CapabilityContractRef {
        capability_id: request.capability_id,
        version: descriptor.version.clone(),
        build_hash: entry.build_hash.clone(),
        health: entry.health,
    };
    let body = match request.level {
        CapabilityDisclosureLevel::L0 => CapabilityDisclosureBody::L0 {
            purpose: capability_purpose(request.capability_id).to_owned(),
        },
        CapabilityDisclosureLevel::L1 => CapabilityDisclosureBody::L1 {
            summary: capability_purpose(request.capability_id).to_owned(),
            input_type: descriptor.input_type.clone(),
            output_type: descriptor.output_type.clone(),
            supports_cancel: descriptor.supports_cancel,
            reviewed_recipes: reviewed_recipes.to_vec(),
            reviewed_recipes_truncated,
        },
        CapabilityDisclosureLevel::L2 => CapabilityDisclosureBody::L2 {
            full_schema: capability_input_schema(request.capability_id)?,
        },
    };
    let disclosure = CapabilityDisclosure { contract, body };
    disclosure.validate()?;
    request.validate_against(&disclosure)?;
    Ok(disclosure)
}

/// Reads reviewed Recipe PackDocuments and projects their pinned component
/// Slots from enabled ComponentPacks. Recipes whose pins are not registered and
/// enabled are still listed with `available = false` and no Slot summary.
pub fn reviewed_recipe_disclosures(
    uow: &mut dyn UnitOfWork,
) -> CoreResult<(Vec<CapabilityReviewedRecipe>, bool)> {
    within_transaction(uow, |repositories| {
        let documents = repositories
            .content()
            .list_pack_documents(PackDocumentKind::Recipe)?;
        let packs = repositories.content().list_component_packs()?;
        let enabled: BTreeMap<(String, String), _> = packs
            .into_iter()
            .filter(|pack| pack.lifecycle_state == CapabilityPackLifecycleState::Enabled)
            .map(|pack| {
                (
                    (
                        pack.manifest.pack_id.as_str().to_owned(),
                        pack.manifest.version.clone(),
                    ),
                    pack.manifest,
                )
            })
            .collect();
        let mut summaries = Vec::new();
        for document in documents {
            document.validate()?;
            let manifest = document.recipe_manifest()?;
            let mut available = true;
            let mut slots = Vec::new();
            for pin in &manifest.components {
                let pack = enabled.get(&(pin.pack_id.as_str().to_owned(), pin.version.clone()));
                match pack.and_then(|pack| {
                    pack.components
                        .iter()
                        .find(|component| component.component_id == pin.component_id)
                }) {
                    Some(component) => {
                        for slot in &component.slots {
                            slots.push(CapabilitySlotSummary {
                                component_id: pin.component_id.clone(),
                                version: pin.version.clone(),
                                slot_name: slot.name.clone(),
                                kind: slot.kind,
                                required: slot.required,
                                has_default: slot.default.is_some(),
                                max_text_bytes: slot.max_text_bytes,
                                minimum: slot.minimum,
                                maximum: slot.maximum,
                                unit: slot.unit.clone(),
                            });
                        }
                    }
                    None => available = false,
                }
            }
            let mut allowed_features = manifest
                .allowed_features
                .iter()
                .cloned()
                .collect::<Vec<_>>();
            allowed_features.sort();
            summaries.push(CapabilityReviewedRecipe {
                recipe_id: manifest.recipe_id,
                version: manifest.version,
                content_hash: document.content_hash,
                title: manifest.title,
                summary: manifest.summary,
                scenario_tags: manifest.scenario_tags,
                required_inputs: manifest.required_inputs,
                allowed_features,
                available,
                slots,
            });
        }
        summaries.sort_by(|left, right| {
            left.recipe_id
                .cmp(&right.recipe_id)
                .then_with(|| left.version.cmp(&right.version))
        });
        let truncated = summaries.len() > MAX_DISCLOSED_REVIEWED_RECIPES;
        summaries.truncate(MAX_DISCLOSED_REVIEWED_RECIPES);
        for recipe in &summaries {
            recipe.validate()?;
        }
        Ok((summaries, truncated))
    })
}

fn capability_purpose(capability_id: CapabilityId) -> &'static str {
    match capability_id {
        CapabilityId::Scene2DRender => {
            "Render a reviewed 2D composition into deterministic frame sequences"
        }
        CapabilityId::MediaProbe => "Probe a media source and report stream metadata",
        CapabilityId::MediaCompose => "Encode rendered frames into a video media artifact",
        CapabilityId::MediaOps => "Decode, cut, concatenate, transition, overlay or subtitle media",
        CapabilityId::SourceFetch => "Fetch an authorized direct-link source into managed staging",
        CapabilityId::ContentImport => "Import a local source file into managed content",
    }
}

fn rejected(code: ErrorCode, message: &str, reason: &str) -> CoreError {
    CoreError::new(code, message)
        .with_stage("capability.disclosure")
        .with_details(serde_json::json!({ "reason": reason }))
}
