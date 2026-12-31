//! Deterministic compiler for reviewed-recipe pure-compute prerequisites.
//!
//! Sharing is decided only from the fixed declaration: the caller's permission
//! domain, rules version and budget are part of the decision, and a node is
//! merged only when it declares local pure computation plus exactly equal
//! normative parameters, input hashes, provider implementation, output contract
//! and effects. Side-effecting or indistinguishable declarations are executed
//! separately. No cache state participates in the decision or the hash.

use crate::transaction::within_transaction;
use autov_contracts::canonical::canonical_hash;
use autov_contracts::capability::CapabilityId;
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{NodeId, ProjectId, WorkspaceId};
use autov_contracts::pack_document::PackDocumentKind;
use autov_contracts::plan::EffectKind;
use autov_contracts::ports::UnitOfWork;
use autov_contracts::prerequisite::{
    CompiledRecipePrerequisiteNode, CompiledRecipePrerequisites, RecipePrerequisiteDeclaration,
    RecipePrerequisiteShareRequest, RevisionPrerequisiteRequest, RevisionPrerequisites,
    RECIPE_PREREQUISITE_SCHEMA_VERSION,
};
use autov_contracts::recipe::RecipeManifest;
use std::collections::{BTreeMap, BTreeSet};

pub fn compile_recipe_prerequisites(
    request: &RecipePrerequisiteShareRequest,
) -> CoreResult<CompiledRecipePrerequisites> {
    request.validate()?;
    let mut groups: BTreeMap<String, Vec<&RecipePrerequisiteDeclaration>> = BTreeMap::new();
    for declaration in &request.declarations {
        let key = if is_pure_compute(declaration) {
            equivalence_key(request, declaration)?
        } else {
            format!("exclusive:{}", declaration.declaration_id)
        };
        groups.entry(key).or_default().push(declaration);
    }
    let mut nodes = Vec::with_capacity(groups.len());
    let mut merged_declaration_count = 0u32;
    for (group_key, mut declarations) in groups {
        declarations.sort_by(|left, right| left.declaration_id.cmp(&right.declaration_id));
        let first = declarations[0];
        let pure_compute = is_pure_compute(first);
        let shared = pure_compute && declarations.len() > 1;
        if shared {
            let merged = u32::try_from(declarations.len() - 1)
                .map_err(|_| CoreError::validation("prerequisite merge counter overflow"))?;
            merged_declaration_count = merged_declaration_count
                .checked_add(merged)
                .ok_or_else(|| CoreError::validation("prerequisite merge counter overflow"))?;
        }
        let required_by = declarations
            .iter()
            .flat_map(|declaration| declaration.branch_ids.iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let source_declaration_ids = declarations
            .iter()
            .map(|declaration| declaration.declaration_id.clone())
            .collect();
        let node_hash = canonical_hash(&group_key)?;
        nodes.push(CompiledRecipePrerequisiteNode {
            node_id: NodeId::new(format!("prereq-{}", &node_hash[..16]))?,
            required_by,
            source_declaration_ids,
            shared,
            pure_compute,
            capability: first.capability,
            parameters: first.parameters.clone(),
            provider: first.provider.clone(),
            output_contract: first.output_contract.clone(),
            input_hashes: first.input_hashes.clone(),
            effects: first.effects.clone(),
        });
    }
    let compiled_hash = ContentHash::new(canonical_hash(&(
        RECIPE_PREREQUISITE_SCHEMA_VERSION,
        request.workspace_id.as_str(),
        request.project_id.as_str(),
        request.recipe_id.as_str(),
        request.recipe_version.as_str(),
        &request.recipe_hash,
        request.rules_version.as_str(),
        request.budget_units,
        &nodes,
    ))?)?;
    let result = CompiledRecipePrerequisites {
        schema_version: RECIPE_PREREQUISITE_SCHEMA_VERSION,
        workspace_id: request.workspace_id.clone(),
        project_id: request.project_id.clone(),
        recipe_id: request.recipe_id.clone(),
        recipe_version: request.recipe_version.clone(),
        recipe_hash: request.recipe_hash.clone(),
        rules_version: request.rules_version.clone(),
        budget_units: request.budget_units,
        nodes,
        merged_declaration_count,
        compiled_hash,
    };
    result.validate()?;
    Ok(result)
}

/// Builds the sharing request from a reviewed RecipeManifest document. An
/// empty prerequisite list returns `None`; a non-empty list is validated with
/// the fixed permission domain, rules version and budget before compilation.
pub fn recipe_prerequisite_share_request(
    workspace_id: WorkspaceId,
    project_id: ProjectId,
    manifest: &RecipeManifest,
    recipe_hash: ContentHash,
    rules_version: &str,
    budget_units: u64,
) -> CoreResult<Option<RecipePrerequisiteShareRequest>> {
    manifest.validate()?;
    if manifest.prerequisites.is_empty() {
        return Ok(None);
    }
    let request = RecipePrerequisiteShareRequest {
        schema_version: RECIPE_PREREQUISITE_SCHEMA_VERSION,
        workspace_id,
        project_id,
        recipe_id: manifest.recipe_id.clone(),
        recipe_version: manifest.version.clone(),
        recipe_hash,
        rules_version: rules_version.to_owned(),
        budget_units,
        declarations: manifest.prerequisites.clone(),
    };
    request.validate()?;
    Ok(Some(request))
}

/// Compiles the prerequisite declarations of every Recipe document pinned by a
/// fixed Revision. The pin must still match the registered trusted document;
/// a dangling or tampered pin is rejected. Revisions without Recipe pins yield
/// an empty list.
pub fn compile_revision_prerequisites(
    uow: &mut dyn UnitOfWork,
    request: &RevisionPrerequisiteRequest,
) -> CoreResult<RevisionPrerequisites> {
    request.validate()?;
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "project {} was not found",
                    request.project_id.as_str()
                ))
            })?;
        if project.workspace_id != request.workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "revision prerequisite request targets a different workspace",
            ));
        }
        let revision = repositories
            .revisions()
            .get_revision(&request.revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "revision {} was not found",
                    request.revision_id.as_str()
                ))
            })?;
        if revision.project_id != request.project_id {
            return Err(CoreError::validation(
                "revision prerequisite request revision belongs to a different project",
            ));
        }
        let mut recipes = Vec::new();
        for pin in revision
            .pack_document_pins
            .iter()
            .filter(|pin| pin.kind == PackDocumentKind::Recipe)
        {
            let document = repositories
                .content()
                .get_pack_document(PackDocumentKind::Recipe, &pin.pack_id, &pin.version)?
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "pinned recipe {} {} was not found",
                        pin.pack_id.as_str(),
                        pin.version
                    ))
                })?;
            if !pin.matches(&document) {
                return Err(CoreError::validation(format!(
                    "pinned recipe {} {} does not match the registered document",
                    pin.pack_id.as_str(),
                    pin.version
                )));
            }
            let manifest = document.recipe_manifest()?;
            let Some(share_request) = recipe_prerequisite_share_request(
                request.workspace_id.clone(),
                request.project_id.clone(),
                &manifest,
                document.content_hash.clone(),
                &request.rules_version,
                request.budget_units,
            )?
            else {
                continue;
            };
            recipes.push(compile_recipe_prerequisites(&share_request)?);
        }
        let result = RevisionPrerequisites {
            revision_id: revision.revision_id,
            recipes,
        };
        result.validate()?;
        Ok(result)
    })
}

fn is_pure_compute(declaration: &RecipePrerequisiteDeclaration) -> bool {
    declaration.effects == BTreeSet::from([EffectKind::LocalCompute])
        && matches!(
            declaration.capability,
            CapabilityId::Scene2DRender | CapabilityId::MediaProbe
        )
}

fn equivalence_key(
    request: &RecipePrerequisiteShareRequest,
    declaration: &RecipePrerequisiteDeclaration,
) -> CoreResult<String> {
    Ok(canonical_hash(&(
        RECIPE_PREREQUISITE_SCHEMA_VERSION,
        request.workspace_id.as_str(),
        request.project_id.as_str(),
        request.rules_version.as_str(),
        request.budget_units,
        declaration.capability,
        &declaration.parameters,
        &declaration.provider,
        &declaration.output_contract,
        &declaration.input_hashes,
        &declaration.effects,
    ))?)
}
