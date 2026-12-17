//! Minimal reviewed semantic views of component packs and model manifests.
//!
//! These types are transient projections used to derive
//! [`SemanticTargetDeclaration`]s. They are not a tag database, a second
//! semantic state, or a replacement for the full component-pack/model
//! manifests.

use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{validate_identifier, AssetId, ComponentInstanceId, PackId, RevisionId};
use crate::semantic::{
    SemanticContractVersion, SemanticTargetDeclaration, SemanticTargetKey, SemanticTargetScope,
    StableTargetRef,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const MAX_VERSION_LEN: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentPackSemanticManifest {
    pub pack_id: PackId,
    pub version: String,
    pub hash: ContentHash,
    pub components: Vec<ComponentSemanticDefinition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentSemanticDefinition {
    pub component_id: String,
    pub stable_subobjects: Vec<String>,
    pub semantics: Vec<ComponentSemanticEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentSemanticEntry {
    pub key: SemanticTargetKey,
    pub targets: Vec<String>,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentPackInstanceBinding {
    pub revision_id: RevisionId,
    pub instance_id: ComponentInstanceId,
    pub component_id: String,
    pub pack_id: PackId,
    pub version: String,
    pub hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelSemanticManifest {
    pub asset_id: AssetId,
    pub version: String,
    pub hash: ContentHash,
    pub parts: Vec<String>,
    pub anchors: Vec<String>,
    pub semantics: Vec<ModelSemanticEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelSemanticEntry {
    pub key: SemanticTargetKey,
    pub targets: Vec<ModelSemanticTarget>,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelSemanticTarget {
    Part { part_id: String },
    Anchor { anchor_id: String },
}

impl ModelSemanticTarget {
    fn id(&self) -> &str {
        match self {
            Self::Part { part_id } => part_id,
            Self::Anchor { anchor_id } => anchor_id,
        }
    }
}

/// Projects one reviewed component instance binding into semantic
/// declarations for its fixed Revision and pack version.
pub fn component_semantic_declarations(
    manifest: &ComponentPackSemanticManifest,
    binding: &ComponentPackInstanceBinding,
) -> CoreResult<Vec<SemanticTargetDeclaration>> {
    validate_component_manifest(manifest)?;
    validate_identifier_value(&binding.component_id, "invalid_component_id")?;
    validate_manifest_version(&binding.version)?;
    if binding.pack_id != manifest.pack_id
        || binding.version != manifest.version
        || binding.hash != manifest.hash
    {
        return Err(rejected(
            ErrorCode::ValidationFailed,
            "component binding does not match the reviewed pack version",
            "pack_binding_mismatch",
        ));
    }
    let component = manifest
        .components
        .iter()
        .find(|component| component.component_id == binding.component_id)
        .ok_or_else(|| {
            rejected(
                ErrorCode::NotFound,
                "component is not declared by the reviewed pack",
                "unknown_component",
            )
        })?;
    let scope = SemanticTargetScope::Component {
        instance_id: binding.instance_id.clone(),
    };
    let contract_version = SemanticContractVersion::ComponentPack {
        pack_id: manifest.pack_id.clone(),
        version: manifest.version.clone(),
        hash: manifest.hash.clone(),
    };
    let mut declarations = Vec::new();
    for entry in &component.semantics {
        let source = format!(
            "component_pack:{}@{}#component:{}#{}:{}",
            manifest.pack_id,
            manifest.version,
            component.component_id,
            key_kind(&entry.key),
            entry.key.name()
        );
        for target_id in &entry.targets {
            let declaration = SemanticTargetDeclaration {
                revision_id: binding.revision_id.clone(),
                scope: scope.clone(),
                key: entry.key.clone(),
                target: StableTargetRef::ComponentSubobject {
                    instance_id: binding.instance_id.clone(),
                    subobject_id: target_id.clone(),
                },
                contract_version: contract_version.clone(),
                source: source.clone(),
                locked: entry.locked,
            };
            declaration.validate()?;
            declarations.push(declaration);
        }
    }
    Ok(declarations)
}

/// Projects one reviewed model manifest into semantic declarations for a fixed
/// Revision and model asset version.
pub fn model_semantic_declarations(
    revision_id: &RevisionId,
    manifest: &ModelSemanticManifest,
) -> CoreResult<Vec<SemanticTargetDeclaration>> {
    validate_model_manifest(manifest)?;
    let scope = SemanticTargetScope::Model {
        asset_id: manifest.asset_id.clone(),
    };
    let contract_version = SemanticContractVersion::ModelAsset {
        asset_id: manifest.asset_id.clone(),
        version: manifest.version.clone(),
        hash: manifest.hash.clone(),
    };
    let mut declarations = Vec::new();
    for entry in &manifest.semantics {
        let source = format!(
            "model_manifest:{}@{}#{}:{}",
            manifest.asset_id,
            manifest.version,
            key_kind(&entry.key),
            entry.key.name()
        );
        for target in &entry.targets {
            let stable_target = match target {
                ModelSemanticTarget::Part { part_id } => StableTargetRef::ModelPart {
                    asset_id: manifest.asset_id.clone(),
                    part_id: part_id.clone(),
                },
                ModelSemanticTarget::Anchor { anchor_id } => StableTargetRef::ModelAnchor {
                    asset_id: manifest.asset_id.clone(),
                    anchor_id: anchor_id.clone(),
                },
            };
            let declaration = SemanticTargetDeclaration {
                revision_id: revision_id.clone(),
                scope: scope.clone(),
                key: entry.key.clone(),
                target: stable_target,
                contract_version: contract_version.clone(),
                source: source.clone(),
                locked: entry.locked,
            };
            declaration.validate()?;
            declarations.push(declaration);
        }
    }
    Ok(declarations)
}

fn validate_component_manifest(manifest: &ComponentPackSemanticManifest) -> CoreResult<()> {
    validate_manifest_version(&manifest.version)?;
    if manifest.components.is_empty() {
        return Err(rejected(
            ErrorCode::ValidationFailed,
            "component pack semantic manifest must declare at least one component",
            "empty_component_list",
        ));
    }
    let mut component_ids = BTreeSet::new();
    for component in &manifest.components {
        validate_identifier_value(&component.component_id, "invalid_component_id")?;
        if !component_ids.insert(component.component_id.clone()) {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "component ids must be unique inside one pack",
                "duplicate_component_id",
            ));
        }
        validate_component_semantics(
            &component.component_id,
            &component.stable_subobjects,
            &component.semantics,
        )?;
    }
    Ok(())
}

/// Shared validation for reviewed component semantic declarations. The full
/// component-pack manifest delegates here so one semantic rule set is used.
pub(crate) fn validate_component_semantics(
    component_id: &str,
    stable_subobjects: &[String],
    semantics: &[ComponentSemanticEntry],
) -> CoreResult<()> {
    validate_identifier_value(component_id, "invalid_component_id")?;
    let mut declared_subobjects = BTreeSet::new();
    for subobject_id in stable_subobjects {
        validate_identifier_value(subobject_id, "invalid_stable_subobject")?;
        if !declared_subobjects.insert(subobject_id.clone()) {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "stable subobject ids must be unique inside one component",
                "duplicate_stable_subobject",
            ));
        }
    }
    let mut semantic_keys = BTreeSet::new();
    for entry in semantics {
        validate_identifier_value(entry.key.name(), "invalid_semantic_name")?;
        if !semantic_keys.insert(key_identity(&entry.key)) {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "semantic keys must be unique inside one component",
                "duplicate_semantic_key",
            ));
        }
        validate_target_list(&entry.targets)?;
        let mut targets = BTreeSet::new();
        for target_id in &entry.targets {
            validate_identifier_value(target_id, "invalid_stable_subobject")?;
            if !targets.insert(target_id.clone()) {
                return Err(rejected(
                    ErrorCode::ValidationFailed,
                    "one semantic entry must not repeat its target",
                    "duplicate_semantic_target",
                ));
            }
            if !declared_subobjects.contains(target_id) {
                return Err(rejected(
                    ErrorCode::ValidationFailed,
                    "semantic target is not a declared stable subobject",
                    "unknown_semantic_target",
                ));
            }
        }
    }
    Ok(())
}

fn validate_model_manifest(manifest: &ModelSemanticManifest) -> CoreResult<()> {
    validate_manifest_version(&manifest.version)?;
    let mut parts = BTreeSet::new();
    for part_id in &manifest.parts {
        validate_identifier_value(part_id, "invalid_model_part")?;
        if !parts.insert(part_id.clone()) {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "model part ids must be unique inside one manifest",
                "duplicate_model_part",
            ));
        }
    }
    let mut anchors = BTreeSet::new();
    for anchor_id in &manifest.anchors {
        validate_identifier_value(anchor_id, "invalid_model_anchor")?;
        if !anchors.insert(anchor_id.clone()) {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "model anchor ids must be unique inside one manifest",
                "duplicate_model_anchor",
            ));
        }
    }
    let mut semantic_keys = BTreeSet::new();
    for entry in &manifest.semantics {
        validate_identifier_value(entry.key.name(), "invalid_semantic_name")?;
        if !semantic_keys.insert(key_identity(&entry.key)) {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "semantic keys must be unique inside one model manifest",
                "duplicate_semantic_key",
            ));
        }
        validate_target_list(&entry.targets)?;
        let mut targets = BTreeSet::new();
        for target in &entry.targets {
            let target_id = target.id();
            if !targets.insert((target_kind(target), target_id.to_owned())) {
                return Err(rejected(
                    ErrorCode::ValidationFailed,
                    "one semantic entry must not repeat its target",
                    "duplicate_semantic_target",
                ));
            }
            let exists = match target {
                ModelSemanticTarget::Part { part_id } => parts.contains(part_id),
                ModelSemanticTarget::Anchor { anchor_id } => anchors.contains(anchor_id),
            };
            if !exists {
                return Err(rejected(
                    ErrorCode::ValidationFailed,
                    "semantic target is not a declared model part or anchor",
                    "unknown_semantic_target",
                ));
            }
        }
    }
    Ok(())
}

fn validate_manifest_version(version: &str) -> CoreResult<()> {
    if version.trim().is_empty() || version.len() > MAX_VERSION_LEN {
        return Err(rejected(
            ErrorCode::ValidationFailed,
            "semantic manifest version must be a non-empty bounded string",
            "invalid_manifest_version",
        ));
    }
    Ok(())
}

fn validate_identifier_value(value: &str, reason: &str) -> CoreResult<()> {
    validate_identifier(value).map_err(|_| {
        rejected(
            ErrorCode::ValidationFailed,
            "semantic source identifiers must be bounded ASCII identifiers",
            reason,
        )
    })
}

fn validate_target_list<T>(targets: &[T]) -> CoreResult<()> {
    if targets.is_empty() {
        return Err(rejected(
            ErrorCode::ValidationFailed,
            "semantic entries must declare at least one target",
            "invalid_semantic_targets",
        ));
    }
    Ok(())
}

fn key_kind(key: &SemanticTargetKey) -> &'static str {
    match key {
        SemanticTargetKey::Slot { .. } => "slot",
        SemanticTargetKey::Group { .. } => "group",
        SemanticTargetKey::Role { .. } => "role",
    }
}

fn key_identity(key: &SemanticTargetKey) -> (u8, String) {
    let kind = match key {
        SemanticTargetKey::Slot { .. } => 0,
        SemanticTargetKey::Group { .. } => 1,
        SemanticTargetKey::Role { .. } => 2,
    };
    (kind, key.name().to_owned())
}

fn target_kind(target: &ModelSemanticTarget) -> u8 {
    match target {
        ModelSemanticTarget::Part { .. } => 0,
        ModelSemanticTarget::Anchor { .. } => 1,
    }
}

fn rejected(code: ErrorCode, message: &str, reason: &str) -> CoreError {
    CoreError::new(code, message)
        .with_stage("semantic.source")
        .with_details(serde_json::json!({ "reason": reason }))
}
