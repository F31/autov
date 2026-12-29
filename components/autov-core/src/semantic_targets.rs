//! Composition-bound validation for finite semantic target queries.
//!
//! The contract resolver decides uniqueness/selection from reviewed
//! declarations. This module additionally proves that each resolved stable
//! target belongs to the fixed Composition and scene scope. It does not read or
//! write a semantic tag database.

use crate::transaction::within_transaction;
use autov_contracts::composition::Composition;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::semantic::{
    resolve_semantic_target, ResolveSemanticTargetRequest, SemanticContractVersion,
    SemanticTargetDeclaration, SemanticTargetQuery, SemanticTargetResolution, SemanticTargetScope,
    StableTargetRef,
};

/// Resolves semantic declarations and checks every resolved target against the
/// supplied Composition. Component targets are checked against the fixed
/// component instance and its pinned pack version. Model and cue targets are
/// rejected until those object models exist in the Base IR.
pub fn resolve_semantic_target_in_composition(
    composition: &Composition,
    query: &SemanticTargetQuery,
    declarations: &[SemanticTargetDeclaration],
) -> CoreResult<SemanticTargetResolution> {
    let resolution = resolve_semantic_target(query, declarations)?;
    match &resolution {
        SemanticTargetResolution::Unique(target) => {
            validate_target(
                composition,
                &query.scope,
                &target.target,
                &query.contract_version,
            )?;
        }
        SemanticTargetResolution::Multiple(targets) => {
            for target in targets {
                validate_target(
                    composition,
                    &query.scope,
                    &target.target,
                    &query.contract_version,
                )?;
            }
        }
    }
    Ok(resolution)
}

pub fn resolve_semantic_target_in_revision(
    uow: &mut dyn UnitOfWork,
    request: &ResolveSemanticTargetRequest,
) -> CoreResult<SemanticTargetResolution> {
    within_transaction(uow, |repositories| {
        let revision = repositories
            .revisions()
            .get_revision(&request.query.revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "semantic query revision {} was not found",
                    request.query.revision_id
                ))
            })?;
        resolve_semantic_target_in_composition(
            &revision.composition,
            &request.query,
            &request.declarations,
        )
    })
}

fn validate_target(
    composition: &Composition,
    scope: &SemanticTargetScope,
    target: &StableTargetRef,
    contract_version: &SemanticContractVersion,
) -> CoreResult<()> {
    match scope {
        SemanticTargetScope::Scene { scene_id } => match target {
            StableTargetRef::Scene(target_scene_id) => {
                if target_scene_id != scene_id {
                    return Err(rejected(
                        ErrorCode::ValidationFailed,
                        "semantic target scene does not match the query scope",
                        "target_outside_scope",
                    ));
                }
                if composition.scene(scene_id).is_none() {
                    return Err(not_in_composition(
                        "scene target is not in the fixed Composition",
                    ));
                }
                Ok(())
            }
            StableTargetRef::Layer(layer_id) => {
                let Some(scene) = composition.scene(scene_id) else {
                    return Err(not_in_composition(
                        "scene scope is not in the fixed Composition",
                    ));
                };
                if scene.layers.iter().any(|layer| &layer.id == layer_id) {
                    Ok(())
                } else {
                    Err(not_in_composition(
                        "layer target is not in the scoped scene",
                    ))
                }
            }
            StableTargetRef::Track(track_id) => {
                if &composition.primary_scene_track.id == track_id
                    || composition.tracks.iter().any(|track| &track.id == track_id)
                {
                    Ok(())
                } else {
                    Err(not_in_composition(
                        "track target is not in the fixed Composition",
                    ))
                }
            }
            StableTargetRef::Cue(_) => Err(unsupported(
                "cue semantic targets require the Cue model",
                "cue_target_unavailable",
            )),
            StableTargetRef::ComponentSubobject { .. }
            | StableTargetRef::ModelPart { .. }
            | StableTargetRef::ModelAnchor { .. } => Err(unsupported(
                "target kind does not belong to a scene scope",
                "target_scope_mismatch",
            )),
        },
        SemanticTargetScope::Component { instance_id } => {
            let instance = composition.component(instance_id).ok_or_else(|| {
                not_in_composition("component instance is not in the fixed Composition")
            })?;
            let SemanticContractVersion::ComponentPack {
                pack_id,
                version,
                hash,
            } = contract_version
            else {
                return Err(rejected(
                    ErrorCode::ValidationFailed,
                    "component semantic targets require a pinned component pack version",
                    "component_pack_mismatch",
                ));
            };
            if &instance.pack_id != pack_id
                || &instance.pack_version != version
                || &instance.pack_hash != hash
            {
                return Err(rejected(
                    ErrorCode::ValidationFailed,
                    "semantic query does not match the fixed component pack version",
                    "component_pack_mismatch",
                ));
            }
            match target {
                StableTargetRef::ComponentSubobject {
                    instance_id: target_instance_id,
                    subobject_id,
                } => {
                    if target_instance_id != instance_id {
                        return Err(rejected(
                            ErrorCode::ValidationFailed,
                            "component target does not match the query scope",
                            "target_outside_scope",
                        ));
                    }
                    if instance
                        .stable_subobject_ids
                        .iter()
                        .any(|declared| declared == subobject_id)
                    {
                        Ok(())
                    } else {
                        Err(not_in_composition(
                            "component subobject is not declared by the fixed instance",
                        ))
                    }
                }
                _ => Err(rejected(
                    ErrorCode::ValidationFailed,
                    "component semantic target must be a stable subobject of the scoped instance",
                    "target_scope_mismatch",
                )),
            }
        }
        SemanticTargetScope::Model { .. } => Err(unsupported(
            "model semantic targets require a model entity in the Base IR",
            "model_target_unavailable",
        )),
    }
}

fn not_in_composition(message: &str) -> CoreError {
    CoreError::not_found(message)
        .with_stage("semantic.target")
        .with_details(serde_json::json!({ "reason": "target_not_in_composition" }))
}

fn unsupported(message: &str, reason: &str) -> CoreError {
    rejected(ErrorCode::UnsupportedCapability, message, reason)
}

fn rejected(code: ErrorCode, message: &str, reason: &str) -> CoreError {
    CoreError::new(code, message)
        .with_stage("semantic.target")
        .with_details(serde_json::json!({ "reason": reason }))
}
