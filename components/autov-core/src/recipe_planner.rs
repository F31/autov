//! M1 reviewed-recipe candidate retrieval.
//!
//! Retrieval only reads registered recipe documents and capability pack
//! metadata. It never binds components, submits a DAG, or creates material;
//! gaps are reported structurally for the caller to decide on a proposal.

use crate::transaction::within_transaction;
use autov_contracts::error::CoreResult;
use autov_contracts::pack_document::PackDocumentKind;
use autov_contracts::pack_lifecycle::CapabilityPackLifecycleState;
use autov_contracts::ports::UnitOfWork;
use autov_contracts::recipe::{RecipeCandidate, RecipeCandidateQuery};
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
