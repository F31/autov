//! Composition-bound validation for finite semantic target queries.
//!
//! The contract resolver decides uniqueness/selection from reviewed
//! declarations. This module additionally proves that each resolved stable
//! target belongs to the fixed Composition and scene scope. It does not read or
//! write a semantic tag database.

use autov_contracts::composition::Composition;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::semantic::{
    resolve_semantic_target, SemanticTargetDeclaration, SemanticTargetQuery,
    SemanticTargetResolution, SemanticTargetScope, StableTargetRef,
};

/// Resolves semantic declarations and checks every resolved target against the
/// supplied Composition. Component, model and cue targets are rejected until
/// those object models exist in the Base IR.
pub fn resolve_semantic_target_in_composition(
    composition: &Composition,
    query: &SemanticTargetQuery,
    declarations: &[SemanticTargetDeclaration],
) -> CoreResult<SemanticTargetResolution> {
    let resolution = resolve_semantic_target(query, declarations)?;
    match &resolution {
        SemanticTargetResolution::Unique(target) => {
            validate_target(composition, &query.scope, &target.target)?;
        }
        SemanticTargetResolution::Multiple(targets) => {
            for target in targets {
                validate_target(composition, &query.scope, &target.target)?;
            }
        }
    }
    Ok(resolution)
}

fn validate_target(
    composition: &Composition,
    scope: &SemanticTargetScope,
    target: &StableTargetRef,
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
        SemanticTargetScope::Component { .. } | SemanticTargetScope::Model { .. } => {
            Err(unsupported(
                "component and model semantic targets require their object models",
                "component_model_target_unavailable",
            ))
        }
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
