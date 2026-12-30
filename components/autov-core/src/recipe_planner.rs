//! M1 reviewed-recipe candidate retrieval.
//!
//! Retrieval only reads registered recipe documents and capability pack
//! metadata. It never binds components, submits a DAG, or creates material;
//! gaps are reported structurally for the caller to decide on a proposal.

use crate::transaction::within_transaction;
use autov_contracts::component::ComponentSlotValue;
use autov_contracts::error::CoreError;
use autov_contracts::error::CoreResult;
use autov_contracts::ids::PackId;
use autov_contracts::pack_document::PackDocumentKind;
use autov_contracts::pack_lifecycle::CapabilityPackLifecycleState;
use autov_contracts::ports::UnitOfWork;
use autov_contracts::recipe::{
    RecipeCandidate, RecipeCandidateQuery, RecipeComponentSlotBinding, RecipeSlotResolution,
    RecipeSlotResolutionRequest,
};
use std::collections::{BTreeMap, BTreeSet};

/// Finds reviewed recipes matching the requested scenario tags.
///
/// A candidate is `ready` only when its required inputs, the features it
/// declares or its enabled component pins require, and every pinned
/// component at the exact version are available. Candidates with gaps are
/// still returned with structured gap details, ordered after ready
/// candidates, then by fewer gaps, more matched tags, recipe id and version.
pub fn find_recipe_candidates(
    uow: &mut dyn UnitOfWork,
    query: &RecipeCandidateQuery,
) -> CoreResult<Vec<RecipeCandidate>> {
    query.validate()?;
    let requested_tags: BTreeSet<&str> = query.scenario_tags.iter().map(String::as_str).collect();
    let available_inputs: BTreeSet<&str> =
        query.available_inputs.iter().map(String::as_str).collect();
    let available_features: BTreeSet<&str> = query
        .available_features
        .iter()
        .map(String::as_str)
        .collect();
    within_transaction(uow, |repositories| {
        let documents = repositories
            .content()
            .list_pack_documents(PackDocumentKind::Recipe)?;
        let component_packs = repositories.content().list_component_packs()?;
        let mut component_features: BTreeMap<(String, String, String), BTreeSet<String>> =
            BTreeMap::new();
        for pack in component_packs {
            if pack.lifecycle_state != CapabilityPackLifecycleState::Enabled {
                continue;
            }
            for component in &pack.manifest.components {
                component_features.insert(
                    (
                        pack.manifest.pack_id.as_str().to_owned(),
                        pack.manifest.version.clone(),
                        component.component_id.clone(),
                    ),
                    component.required_features.clone(),
                );
            }
        }
        let mut candidates = Vec::new();
        for document in documents {
            document.validate()?;
            let manifest = document.recipe_manifest()?;
            let matched_scenario_tags: Vec<String> = manifest
                .scenario_tags
                .iter()
                .filter(|tag| requested_tags.contains(tag.as_str()))
                .cloned()
                .collect();
            if matched_scenario_tags.is_empty() {
                continue;
            }
            let missing_inputs: Vec<String> = manifest
                .required_inputs
                .iter()
                .filter(|input| !available_inputs.contains(input.as_str()))
                .cloned()
                .collect();
            let mut missing_components = Vec::new();
            let mut needed_features = BTreeSet::new();
            for pin in &manifest.components {
                let key = (
                    pin.pack_id.as_str().to_owned(),
                    pin.version.clone(),
                    pin.component_id.clone(),
                );
                match component_features.get(&key) {
                    Some(features) => needed_features.extend(features.iter().cloned()),
                    None => missing_components.push(pin.clone()),
                }
            }
            let unavailable_features: Vec<String> = needed_features
                .into_iter()
                .filter(|feature| !available_features.contains(feature.as_str()))
                .collect();
            let ready = missing_inputs.is_empty()
                && unavailable_features.is_empty()
                && missing_components.is_empty();
            candidates.push(RecipeCandidate {
                manifest,
                content_hash: document.content_hash,
                matched_scenario_tags,
                missing_inputs,
                unavailable_features,
                missing_components,
                ready,
            });
        }
        candidates.sort_by(|left, right| {
            let gap_count = |candidate: &RecipeCandidate| {
                candidate.missing_inputs.len()
                    + candidate.unavailable_features.len()
                    + candidate.missing_components.len()
            };
            right
                .ready
                .cmp(&left.ready)
                .then_with(|| gap_count(left).cmp(&gap_count(right)))
                .then_with(|| {
                    right
                        .matched_scenario_tags
                        .len()
                        .cmp(&left.matched_scenario_tags.len())
                })
                .then_with(|| left.manifest.recipe_id.cmp(&right.manifest.recipe_id))
                .then_with(|| left.manifest.version.cmp(&right.manifest.version))
        });
        Ok(candidates)
    })
}

/// Resolves explicit component slot values for one registered recipe, fills
/// reviewed defaults and reports missing required slots without inventing
/// values. It does not write a Revision or authorize production.
pub fn resolve_recipe_slots(
    uow: &mut dyn UnitOfWork,
    request: &RecipeSlotResolutionRequest,
) -> CoreResult<RecipeSlotResolution> {
    request.validate()?;
    let pack_id = PackId::new(&request.recipe_id)?;
    within_transaction(uow, |repositories| {
        let document = repositories
            .content()
            .get_pack_document(PackDocumentKind::Recipe, &pack_id, &request.version)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "recipe {}@{} is not registered",
                    request.recipe_id, request.version
                ))
                .with_stage("recipe.slot")
            })?;
        document.validate()?;
        let manifest = document.recipe_manifest()?;
        for assignment in &request.assignments {
            if !manifest.components.iter().any(|pin| {
                pin.pack_id == assignment.pack_id
                    && pin.version == assignment.version
                    && pin.component_id == assignment.component_id
            }) {
                return Err(CoreError::validation(format!(
                    "recipe slot assignment targets component {}@{}:{} which {}@{} does not pin",
                    assignment.pack_id,
                    assignment.version,
                    assignment.component_id,
                    request.recipe_id,
                    request.version
                ))
                .with_stage("recipe.slot"));
            }
        }
        let component_packs = repositories.content().list_component_packs()?;
        let mut enabled_packs = BTreeMap::new();
        for pack in &component_packs {
            if pack.lifecycle_state != CapabilityPackLifecycleState::Enabled {
                continue;
            }
            enabled_packs.insert(
                (pack.manifest.pack_id.clone(), pack.manifest.version.clone()),
                pack,
            );
        }
        let mut supplied: BTreeMap<(String, String, String), BTreeMap<String, ComponentSlotValue>> =
            BTreeMap::new();
        for assignment in &request.assignments {
            supplied
                .entry((
                    assignment.pack_id.as_str().to_owned(),
                    assignment.version.clone(),
                    assignment.component_id.clone(),
                ))
                .or_default()
                .insert(assignment.slot_name.clone(), assignment.value.clone());
        }
        let empty_supplied: BTreeMap<String, ComponentSlotValue> = BTreeMap::new();
        let mut components = Vec::new();
        for pin in &manifest.components {
            let pack = enabled_packs
                .get(&(pin.pack_id.clone(), pin.version.clone()))
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "component pack {}@{} pinned by recipe {}@{} is not enabled",
                        pin.pack_id, pin.version, manifest.recipe_id, manifest.version
                    ))
                    .with_stage("recipe.slot")
                })?;
            let supplied_slots = supplied
                .get(&(
                    pin.pack_id.as_str().to_owned(),
                    pin.version.clone(),
                    pin.component_id.clone(),
                ))
                .unwrap_or(&empty_supplied);
            let resolved = pack
                .manifest
                .resolve_component_slot_values(&pin.component_id, supplied_slots)?;
            let ready = resolved.missing_required_slots.is_empty();
            components.push(RecipeComponentSlotBinding {
                component: pin.clone(),
                slot_values: resolved.slot_values,
                defaulted_slots: resolved.defaulted_slots,
                missing_required_slots: resolved.missing_required_slots,
                ready,
            });
        }
        let ready = components.iter().all(|component| component.ready);
        Ok(RecipeSlotResolution {
            recipe_id: manifest.recipe_id,
            version: manifest.version,
            recipe_hash: document.content_hash,
            components,
            ready,
        })
    })
}
