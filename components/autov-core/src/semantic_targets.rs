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
    resolve_semantic_target, ResolveComponentSemanticTargetRequest, ResolveSemanticTargetRequest,
    SemanticContractVersion, SemanticTargetDeclaration, SemanticTargetQuery,
    SemanticTargetResolution, SemanticTargetScope, StableTargetRef,
};
use autov_contracts::semantic_source::{
    component_semantic_declarations, ComponentPackInstanceBinding,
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

/// Resolves a component-scoped semantic target using only semantic
/// declarations projected from the reviewed ComponentPack revisions pinned by
/// the fixed Revision. Callers cannot supply arbitrary declarations, and the
/// query must match the exact pack id, version and content hash.
pub fn resolve_component_semantic_target_in_revision(
    uow: &mut dyn UnitOfWork,
    request: &ResolveComponentSemanticTargetRequest,
) -> CoreResult<SemanticTargetResolution> {
    within_transaction(uow, |repositories| {
        let query = &request.query;
        query.validate()?;
        let instance_id = match &query.scope {
            SemanticTargetScope::Component { instance_id } => instance_id,
            _ => {
                return Err(rejected(
                    ErrorCode::ValidationFailed,
                    "trusted component semantic resolution requires component scope",
                    "component_scope_required",
                ));
            }
        };
        let revision = repositories
            .revisions()
            .get_revision(&query.revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "semantic query revision {} was not found",
                    query.revision_id
                ))
            })?;
        let instance = revision.composition.component(instance_id).ok_or_else(|| {
            not_in_composition("component instance is not in the fixed Composition")
        })?;
        let pack = repositories
            .content()
            .get_component_pack(&instance.pack_id, &instance.pack_version)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "component pack {}@{} pinned by revision {} is not registered",
                    instance.pack_id, instance.pack_version, revision.revision_id
                ))
                .with_stage("semantic.target")
            })?;
        if pack.content_hash != instance.pack_hash {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "component instance pack hash does not match the registered pack",
                "component_pack_mismatch",
            ));
        }
        let semantic_manifest = pack.manifest.semantic_manifest()?;
        let binding = ComponentPackInstanceBinding {
            revision_id: revision.revision_id.clone(),
            instance_id: instance.instance_id.clone(),
            component_id: instance.component_id.clone(),
            pack_id: instance.pack_id.clone(),
            version: instance.pack_version.clone(),
            hash: instance.pack_hash.clone(),
        };
        let declarations = component_semantic_declarations(&semantic_manifest, &binding)?;
        resolve_semantic_target_in_composition(&revision.composition, query, &declarations)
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
