//! M1 reviewed-recipe candidate retrieval, slot resolution and fixed
//! topology proposal preview.
//!
//! Retrieval and proposal preview only read registered recipe documents and
//! capability pack metadata. A proposal is restricted to the recipe's fixed
//! scene/component topology and is submitted through the existing proposal
//! service; no arbitrary DAG can be expressed.

use crate::proposal;
use crate::settings;
use crate::transaction::within_transaction;
use autov_contracts::canonical::canonical_hash;
use autov_contracts::component::ComponentSlotValue;
use autov_contracts::component_pack::{build_component_instance, RegisteredComponentPack};
use autov_contracts::composition::{PlacementMode, Track, TrackItem, TrackItemSource, TrackKind};
use autov_contracts::content::ContentHash;
use autov_contracts::draft::DraftTarget;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{
    ComponentInstanceId, PackId, RevisionId, SceneId, TrackId, TrackItemId,
};
use autov_contracts::pack_document::PackDocumentKind;
use autov_contracts::pack_lifecycle::CapabilityPackLifecycleState;
use autov_contracts::ports::{Repositories, UnitOfWork};
use autov_contracts::project::CompositionCommand;
use autov_contracts::proposal::PreviewChangeRequest;
use autov_contracts::recipe::{
    RecipeBranchKind, RecipeBranchSelection, RecipeCandidate, RecipeCandidateQuery,
    RecipeComponentSlotBinding, RecipeManifest, RecipePlanOutcome, RecipePlanRequest,
    RecipePreparationRequest, RecipePreparationRequirement, RecipePreparationRequirements,
    RecipeProposalPreview, RecipeProposalRequest, RecipeSelection, RecipeSelectionRequest,
    RecipeSlotResolution, RecipeSlotResolutionRequest, PREFERRED_RECIPE_PREFERENCE_KEY,
};
use autov_contracts::time::RationalTime;
use serde::Serialize;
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

/// Selects one ready reviewed recipe for an explicit candidate query.
///
/// Fixed ordering is the candidate order produced by
/// `find_recipe_candidates`. An enabled actor-scoped `preferred_recipe`
/// preference may choose among ready candidates but cannot override missing
/// inputs, unavailable features or missing components. Disabled or unmatched
/// preferences are ignored; the full candidate list keeps its structured gaps.
pub fn select_recipe(
    uow: &mut dyn UnitOfWork,
    request: &RecipeSelectionRequest,
) -> CoreResult<RecipeSelection> {
    request.validate()?;
    let candidates = find_recipe_candidates(
        uow,
        &RecipeCandidateQuery {
            scenario_tags: request.scenario_tags.clone(),
            available_inputs: request.available_inputs.clone(),
            available_features: request.available_features.clone(),
        },
    )?;
    let preferences = settings::list_user_preferences(uow, Some(request.actor_id.as_str()))?;
    let preferred_recipe_id = preferences
        .into_iter()
        .find(|preference| preference.enabled && preference.key == PREFERRED_RECIPE_PREFERENCE_KEY)
        .map(|preference| preference.value.trim().to_owned());
    let selected = preferred_recipe_id
        .as_deref()
        .and_then(|preferred| {
            candidates
                .iter()
                .find(|candidate| candidate.ready && candidate.manifest.recipe_id == preferred)
        })
        .or_else(|| candidates.iter().find(|candidate| candidate.ready))
        .cloned();
    let preference_applied = preferred_recipe_id.as_deref().is_some_and(|preferred| {
        selected
            .as_ref()
            .is_some_and(|candidate| candidate.manifest.recipe_id == preferred)
    });
    Ok(RecipeSelection {
        selected,
        preferred_recipe_id,
        preference_applied,
        candidates,
    })
}

/// Runs M1 planning for one goal query: selects a ready recipe, resolves that
/// recipe's slots, and only when ready previews the fixed-topology proposal.
///
/// Slot assignments targeting component pins not used by the selected recipe
/// are ignored so the same assignment pool can serve competing candidates.
/// No proposal is created while a recipe candidate or required slot gap
/// remains; the structured selection/slot result is returned instead.
pub fn plan_recipe(
    uow: &mut dyn UnitOfWork,
    request: &RecipePlanRequest,
    now_ms: i64,
) -> CoreResult<RecipePlanOutcome> {
    request.validate()?;
    let selection = select_recipe(
        uow,
        &RecipeSelectionRequest {
            actor_id: request.actor_id.clone(),
            scenario_tags: request.scenario_tags.clone(),
            available_inputs: request.available_inputs.clone(),
            available_features: request.available_features.clone(),
        },
    )?;
    let Some(selected) = selection.selected.clone() else {
        let preparation = if let Some(candidate) = selection.candidates.first() {
            let candidate_assignments = request
                .slot_assignments
                .iter()
                .filter(|assignment| {
                    candidate.manifest.components.iter().any(|pin| {
                        pin.pack_id == assignment.pack_id
                            && pin.version == assignment.version
                            && pin.component_id == assignment.component_id
                    })
                })
                .cloned()
                .collect::<Vec<_>>();
            Some(recipe_preparation_requirements(
                uow,
                &RecipePreparationRequest {
                    recipe_id: candidate.manifest.recipe_id.clone(),
                    version: candidate.manifest.version.clone(),
                    available_inputs: request.available_inputs.clone(),
                    available_features: request.available_features.clone(),
                    slot_assignments: candidate_assignments,
                },
            )?)
        } else {
            None
        };
        return Ok(RecipePlanOutcome {
            selection,
            slot_resolution: None,
            proposal: None,
            preparation,
        });
    };
    let recipe_id = selected.manifest.recipe_id.clone();
    let recipe_version = selected.manifest.version.clone();
    let assignments = request
        .slot_assignments
        .iter()
        .filter(|assignment| {
            selected.manifest.components.iter().any(|pin| {
                pin.pack_id == assignment.pack_id
                    && pin.version == assignment.version
                    && pin.component_id == assignment.component_id
            })
        })
        .cloned()
        .collect::<Vec<_>>();
    let slot_resolution = resolve_recipe_slots(
        uow,
        &RecipeSlotResolutionRequest {
            recipe_id: recipe_id.clone(),
            version: recipe_version.clone(),
            assignments: assignments.clone(),
        },
    )?;
    if !slot_resolution.ready {
        let preparation = Some(recipe_preparation_requirements(
            uow,
            &RecipePreparationRequest {
                recipe_id: recipe_id.clone(),
                version: recipe_version.clone(),
                available_inputs: request.available_inputs.clone(),
                available_features: request.available_features.clone(),
                slot_assignments: assignments.clone(),
            },
        )?);
        return Ok(RecipePlanOutcome {
            selection,
            slot_resolution: Some(slot_resolution),
            proposal: None,
            preparation,
        });
    }
    let branch_selections = request
        .branch_selections
        .iter()
        .filter(|selection| {
            selected
                .manifest
                .optional_branches
                .iter()
                .any(|branch| branch.branch_id == selection.branch_id)
        })
        .cloned()
        .collect::<Vec<RecipeBranchSelection>>();
    let proposal = preview_recipe_proposal(
        uow,
        &RecipeProposalRequest {
            workspace_id: request.workspace_id.clone(),
            project_id: request.project_id.clone(),
            actor_id: request.actor_id.clone(),
            base_revision_id: request.base_revision_id.clone(),
            recipe_id,
            recipe_version,
            slot_assignments: assignments,
            branch_selections,
        },
        now_ms,
    )?;
    Ok(RecipePlanOutcome {
        selection,
        slot_resolution: Some(slot_resolution),
        proposal: Some(proposal),
        preparation: None,
    })
}

/// Lists only the real preparation requirements for one reviewed recipe:
/// missing inputs, unavailable required features, missing/disabled component
/// packs or components, and missing required component slots. It never creates
/// a Preparation plan, asset, pack or TTS request.
pub fn recipe_preparation_requirements(
    uow: &mut dyn UnitOfWork,
    request: &RecipePreparationRequest,
) -> CoreResult<RecipePreparationRequirements> {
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
                .with_stage("recipe.preparation")
            })?;
        document.validate()?;
        let manifest = document.recipe_manifest()?;
        for assignment in &request.slot_assignments {
            if !manifest.components.iter().any(|pin| {
                pin.pack_id == assignment.pack_id
                    && pin.version == assignment.version
                    && pin.component_id == assignment.component_id
            }) {
                return Err(CoreError::validation(format!(
                    "recipe preparation assignment targets component {}@{}:{} which {}@{} does not pin",
                    assignment.pack_id,
                    assignment.version,
                    assignment.component_id,
                    request.recipe_id,
                    request.version
                ))
                .with_stage("recipe.preparation"));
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
        for assignment in &request.slot_assignments {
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
        let available_inputs: BTreeSet<&str> = request
            .available_inputs
            .iter()
            .map(String::as_str)
            .collect();
        let available_features: BTreeSet<&str> = request
            .available_features
            .iter()
            .map(String::as_str)
            .collect();
        let mut requirements = Vec::new();
        for input in &manifest.required_inputs {
            if !available_inputs.contains(input.as_str()) {
                requirements.push(RecipePreparationRequirement::Input {
                    name: input.clone(),
                });
            }
        }
        let mut missing_features = BTreeSet::new();
        let mut component_requirements = Vec::new();
        let mut slot_requirements = Vec::new();
        for pin in &manifest.components {
            let Some(pack) = enabled_packs.get(&(pin.pack_id.clone(), pin.version.clone())) else {
                component_requirements.push(RecipePreparationRequirement::Component {
                    pack_id: pin.pack_id.clone(),
                    version: pin.version.clone(),
                    component_id: pin.component_id.clone(),
                });
                continue;
            };
            let Some(component) = pack.manifest.component(&pin.component_id) else {
                component_requirements.push(RecipePreparationRequirement::Component {
                    pack_id: pin.pack_id.clone(),
                    version: pin.version.clone(),
                    component_id: pin.component_id.clone(),
                });
                continue;
            };
            for feature in &component.required_features {
                if !available_features.contains(feature.as_str()) {
                    missing_features.insert(feature.clone());
                }
            }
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
            for slot_name in resolved.missing_required_slots {
                slot_requirements.push(RecipePreparationRequirement::Slot {
                    pack_id: pin.pack_id.clone(),
                    version: pin.version.clone(),
                    component_id: pin.component_id.clone(),
                    slot_name,
                });
            }
        }
        for feature in missing_features {
            requirements.push(RecipePreparationRequirement::Feature { feature });
        }
        requirements.extend(component_requirements);
        requirements.extend(slot_requirements);
        let ready = requirements.is_empty();
        Ok(RecipePreparationRequirements {
            recipe_id: manifest.recipe_id,
            version: manifest.version,
            recipe_hash: document.content_hash,
            requirements,
            ready,
        })
    })
}

struct ResolvedRecipeSlots {
    recipe_hash: ContentHash,
    manifest: RecipeManifest,
    components: Vec<RecipeComponentSlotBinding>,
    ready: bool,
}

fn resolve_recipe_slots_in_repositories(
    repositories: &mut dyn Repositories,
    request: &RecipeSlotResolutionRequest,
) -> CoreResult<(ResolvedRecipeSlots, Vec<RegisteredComponentPack>)> {
    let pack_id = PackId::new(&request.recipe_id)?;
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
    let mut enabled_pack_list = Vec::new();
    for pack in &component_packs {
        if pack.lifecycle_state != CapabilityPackLifecycleState::Enabled {
            continue;
        }
        enabled_packs.insert(
            (pack.manifest.pack_id.clone(), pack.manifest.version.clone()),
            pack,
        );
        enabled_pack_list.push(pack.clone());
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
    Ok((
        ResolvedRecipeSlots {
            recipe_hash: document.content_hash,
            manifest,
            components,
            ready,
        },
        enabled_pack_list,
    ))
}

/// Resolves explicit component slot values for one registered recipe, fills
/// reviewed defaults and reports missing required slots without inventing
/// values. It does not write a Revision or authorize production.
pub fn resolve_recipe_slots(
    uow: &mut dyn UnitOfWork,
    request: &RecipeSlotResolutionRequest,
) -> CoreResult<RecipeSlotResolution> {
    request.validate()?;
    let (resolved, _) = within_transaction(uow, |repositories| {
        resolve_recipe_slots_in_repositories(repositories, request)
    })?;
    Ok(RecipeSlotResolution {
        recipe_id: resolved.manifest.recipe_id,
        version: resolved.manifest.version,
        recipe_hash: resolved.recipe_hash,
        components: resolved.components,
        ready: resolved.ready,
    })
}

#[derive(Serialize)]
struct RecipeSceneIdDigest<'a> {
    base_revision_id: &'a str,
    recipe_hash: &'a str,
    scene_key: &'a str,
}

#[derive(Serialize)]
struct RecipeInstanceIdDigest<'a> {
    base_revision_id: &'a str,
    recipe_hash: &'a str,
    scene_key: &'a str,
    pack_id: &'a str,
    pack_version: &'a str,
    component_id: &'a str,
}

fn recipe_scene_id(
    base_revision_id: &RevisionId,
    recipe_hash: &ContentHash,
    scene_key: &str,
) -> CoreResult<SceneId> {
    let digest = canonical_hash(&RecipeSceneIdDigest {
        base_revision_id: base_revision_id.as_str(),
        recipe_hash: recipe_hash.as_str(),
        scene_key,
    })?;
    SceneId::new(format!("recipe-scene-{}", &digest[..32]))
}

fn recipe_instance_id(
    base_revision_id: &RevisionId,
    recipe_hash: &ContentHash,
    scene_key: &str,
    pin: &autov_contracts::recipe::RecipeComponentPin,
) -> CoreResult<ComponentInstanceId> {
    let digest = canonical_hash(&RecipeInstanceIdDigest {
        base_revision_id: base_revision_id.as_str(),
        recipe_hash: recipe_hash.as_str(),
        scene_key,
        pack_id: pin.pack_id.as_str(),
        pack_version: &pin.version,
        component_id: &pin.component_id,
    })?;
    ComponentInstanceId::new(format!("recipe-instance-{}", &digest[..32]))
}

#[derive(Serialize)]
struct RecipeAudioIdDigest<'a> {
    base_revision_id: &'a str,
    recipe_hash: &'a str,
    branch_id: &'a str,
}

fn recipe_audio_ids(
    base_revision_id: &RevisionId,
    recipe_hash: &ContentHash,
    branch_id: &str,
) -> CoreResult<(TrackId, TrackItemId)> {
    let digest = canonical_hash(&RecipeAudioIdDigest {
        base_revision_id: base_revision_id.as_str(),
        recipe_hash: recipe_hash.as_str(),
        branch_id,
    })?;
    Ok((
        TrackId::new(format!("recipe-audio-track-{}", &digest[..32]))?,
        TrackItemId::new(format!("recipe-audio-item-{}", &digest[..32]))?,
    ))
}

/// Builds a fixed-topology Composition proposal from one reviewed recipe and
/// submits it through the existing preview_change proposal service.
pub fn preview_recipe_proposal(
    uow: &mut dyn UnitOfWork,
    request: &RecipeProposalRequest,
    now_ms: i64,
) -> CoreResult<RecipeProposalPreview> {
    request.validate()?;
    let slot_request = RecipeSlotResolutionRequest {
        recipe_id: request.recipe_id.clone(),
        version: request.recipe_version.clone(),
        assignments: request.slot_assignments.clone(),
    };
    let (resolved, enabled_packs, base_placement, base_timeline_duration) =
        within_transaction(uow, |repositories| {
            let (resolved, enabled_packs) =
                resolve_recipe_slots_in_repositories(repositories, &slot_request)?;
            let base_revision = repositories
                .revisions()
                .get_revision(&request.base_revision_id)?
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "base revision {} not found",
                        request.base_revision_id
                    ))
                    .with_stage("recipe.proposal")
                })?;
            if base_revision.project_id != request.project_id {
                return Err(CoreError::validation(
                    "recipe proposal base revision belongs to a different project",
                )
                .with_stage("recipe.proposal"));
            }
            let base_timeline = base_revision.composition.resolve_primary_timeline()?;
            let base_placement = base_revision.composition.primary_scene_track.placement;
            Ok((
                resolved,
                enabled_packs,
                base_placement,
                base_timeline.total_duration,
            ))
        })?;
    if resolved.manifest.scenes.is_empty() {
        return Err(
            CoreError::validation("recipe does not declare a fixed scene topology")
                .with_stage("recipe.proposal"),
        );
    }
    if !resolved.ready {
        let missing = resolved
            .components
            .iter()
            .flat_map(|binding| {
                binding.missing_required_slots.iter().map(move |slot| {
                    format!(
                        "{}@{}:{}:{}",
                        binding.component.pack_id,
                        binding.component.version,
                        binding.component.component_id,
                        slot
                    )
                })
            })
            .collect::<Vec<_>>();
        return Err(CoreError::validation(format!(
            "recipe proposal is missing required slots: {}",
            missing.join(", ")
        ))
        .with_stage("recipe.proposal"));
    }
    let mut packs = BTreeMap::new();
    for pack in &enabled_packs {
        packs.insert(
            (pack.manifest.pack_id.clone(), pack.manifest.version.clone()),
            pack,
        );
    }
    let mut bindings = BTreeMap::new();
    for binding in &resolved.components {
        bindings.insert(
            (
                binding.component.pack_id.clone(),
                binding.component.version.clone(),
                binding.component.component_id.clone(),
            ),
            binding,
        );
    }
    let mut commands = Vec::new();
    let mut scene_ids = Vec::new();
    let mut component_instance_ids = Vec::new();
    for scene in &resolved.manifest.scenes {
        let scene_id = recipe_scene_id(
            &request.base_revision_id,
            &resolved.recipe_hash,
            &scene.scene_key,
        )?;
        commands.push(CompositionCommand::AddScene {
            scene_id: scene_id.clone(),
            duration: scene.duration,
        });
        scene_ids.push(scene_id.clone());
    }
    let (mut ordered_refs, constraints) = match &base_placement {
        PlacementMode::Sequential {
            ordered_refs,
            constraints,
        } => (ordered_refs.clone(), constraints.clone()),
        PlacementMode::Free { .. } => {
            return Err(CoreError::validation(
                "recipe proposal requires sequential primary scene placement",
            )
            .with_stage("recipe.proposal"));
        }
    };
    ordered_refs.extend(scene_ids.iter().cloned());
    commands.push(CompositionCommand::SetPrimaryPlacement {
        placement: PlacementMode::Sequential {
            ordered_refs,
            constraints,
        },
    });
    for (scene, scene_id) in resolved.manifest.scenes.iter().zip(scene_ids.iter()) {
        for pin in &scene.components {
            let binding = bindings
                .get(&(
                    pin.pack_id.clone(),
                    pin.version.clone(),
                    pin.component_id.clone(),
                ))
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::Internal,
                        "recipe scene references a component binding that was not resolved",
                    )
                    .with_stage("recipe.proposal")
                })?;
            let pack = packs
                .get(&(pin.pack_id.clone(), pin.version.clone()))
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "component pack {}@{} is not enabled",
                        pin.pack_id, pin.version
                    ))
                    .with_stage("recipe.proposal")
                })?;
            let instance_id = recipe_instance_id(
                &request.base_revision_id,
                &resolved.recipe_hash,
                &scene.scene_key,
                pin,
            )?;
            let instance = build_component_instance(
                &pack.manifest,
                scene_id.clone(),
                instance_id.clone(),
                &pin.component_id,
                binding.slot_values.clone(),
                None,
            )?;
            commands.push(CompositionCommand::InstantiateComponent { instance });
            component_instance_ids.push(instance_id);
        }
    }
    let mut recipe_duration = RationalTime::zero();
    for scene in &resolved.manifest.scenes {
        recipe_duration = recipe_duration
            .checked_add(scene.duration)
            .map_err(|error| {
                CoreError::validation(format!("recipe scene duration sum: {error}"))
                    .with_stage("recipe.proposal")
            })?;
    }
    let mut audio_track_ids = Vec::new();
    let mut audio_item_ids = Vec::new();
    for selection in &request.branch_selections {
        let branch = resolved
            .manifest
            .optional_branches
            .iter()
            .find(|branch| branch.branch_id == selection.branch_id)
            .ok_or_else(|| {
                CoreError::validation(format!(
                    "recipe {}@{} does not declare branch {}",
                    resolved.manifest.recipe_id, resolved.manifest.version, selection.branch_id
                ))
                .with_stage("recipe.proposal")
            })?;
        if branch.kind != RecipeBranchKind::ExistingNarration {
            return Err(CoreError::validation(format!(
                "recipe branch {} is not an existing-narration branch",
                selection.branch_id
            ))
            .with_stage("recipe.proposal"));
        }
        let (track_id, item_id) = recipe_audio_ids(
            &request.base_revision_id,
            &resolved.recipe_hash,
            &selection.branch_id,
        )?;
        commands.push(CompositionCommand::AddTrack {
            track: Track {
                id: track_id.clone(),
                kind: TrackKind::Audio,
                z_order: 0,
                muted: false,
                locked: false,
                items: Vec::new(),
            },
        });
        commands.push(CompositionCommand::AddTrackItem {
            track_id: track_id.clone(),
            item: TrackItem {
                id: item_id.clone(),
                source: TrackItemSource::Asset {
                    asset: selection.asset.clone(),
                },
                start: base_timeline_duration,
                duration: recipe_duration,
                source_range: None,
                speed: Default::default(),
            },
        });
        audio_track_ids.push(track_id);
        audio_item_ids.push(item_id);
    }
    let provenance = autov_contracts::proposal::RecipeProposalProvenance {
        recipe_id: resolved.manifest.recipe_id.clone(),
        recipe_version: resolved.manifest.version.clone(),
        recipe_hash: resolved.recipe_hash.clone(),
    };
    let proposal = proposal::preview_change_with_recipe(
        uow,
        &PreviewChangeRequest {
            workspace_id: request.workspace_id.clone(),
            project_id: request.project_id.clone(),
            actor_id: request.actor_id.clone(),
            base_revision_id: request.base_revision_id.clone(),
            targets: vec![DraftTarget::ProjectRoot],
            input_drafts: Vec::new(),
            commands: commands.clone(),
        },
        provenance,
        now_ms,
    )?;
    Ok(RecipeProposalPreview {
        recipe_id: resolved.manifest.recipe_id,
        recipe_version: resolved.manifest.version,
        recipe_hash: resolved.recipe_hash,
        proposal,
        commands,
        scene_ids,
        component_instance_ids,
        audio_track_ids,
        audio_item_ids,
    })
}
