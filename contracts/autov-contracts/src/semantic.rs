//! Pure contracts for finite semantic target addressing.
//!
//! These types are deliberately ephemeral: declarations come from the fixed
//! Revision, reviewed component packs and model manifests, and are supplied to
//! the resolver without creating an independent tag database or writable
//! semantic state.

use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{
    validate_identifier, AssetId, ComponentInstanceId, CueId, LayerId, PackId, RevisionId, SceneId,
    TrackId,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One fixed scope in which semantic names are unique or explicitly multiple.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SemanticTargetScope {
    Scene { scene_id: SceneId },
    Component { instance_id: ComponentInstanceId },
    Model { asset_id: AssetId },
}

impl SemanticTargetScope {
    fn contract_kind(&self) -> &'static str {
        match self {
            Self::Scene { .. } => "revision",
            Self::Component { .. } => "component_pack",
            Self::Model { .. } => "model_asset",
        }
    }
}

/// Version identity pinned by a semantic query. A changed pack/model version
/// must be re-resolved or rejected rather than silently using stale mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SemanticContractVersion {
    Revision,
    ComponentPack {
        pack_id: PackId,
        version: String,
        hash: ContentHash,
    },
    ModelAsset {
        asset_id: AssetId,
        version: String,
        hash: ContentHash,
    },
}

impl SemanticContractVersion {
    fn kind(&self) -> &'static str {
        match self {
            Self::Revision => "revision",
            Self::ComponentPack { .. } => "component_pack",
            Self::ModelAsset { .. } => "model_asset",
        }
    }

    fn validate(&self) -> CoreResult<()> {
        let version = match self {
            Self::Revision => return Ok(()),
            Self::ComponentPack { version, .. } | Self::ModelAsset { version, .. } => version,
        };
        if version.trim().is_empty() || version.len() > 128 {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "semantic contract version must be a non-empty bounded string",
                "invalid_contract_version",
            ));
        }
        Ok(())
    }
}

/// Only explicitly declared semantic names are queryable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SemanticTargetKey {
    Slot { name: String },
    Group { name: String },
    Role { name: String },
}

impl SemanticTargetKey {
    pub fn name(&self) -> &str {
        match self {
            Self::Slot { name } | Self::Group { name } | Self::Role { name } => name,
        }
    }

    fn validate(&self) -> CoreResult<()> {
        validate_identifier(self.name())
            .map_err(|_| {
                rejected(
                    ErrorCode::ValidationFailed,
                    "semantic target names must be bounded ASCII identifiers",
                    "invalid_semantic_name",
                )
            })
            .map(|_| ())
    }
}

/// The caller must opt in explicitly before a namespace may resolve to more
/// than one target. `Single` is the safe default for mutation commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SemanticTargetSelection {
    Single,
    Multiple { max_matches: usize },
}

impl SemanticTargetSelection {
    fn validate(&self) -> CoreResult<()> {
        if matches!(self, Self::Multiple { max_matches: 0 }) {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "multiple semantic selection must allow at least one match",
                "invalid_selection_limit",
            ));
        }
        Ok(())
    }
}

/// Stable target identities reused from the Revision, components and models.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StableTargetRef {
    Scene {
        scene_id: SceneId,
    },
    Layer {
        layer_id: LayerId,
    },
    Track {
        track_id: TrackId,
    },
    Cue {
        cue_id: CueId,
    },
    ComponentSubobject {
        instance_id: ComponentInstanceId,
        subobject_id: String,
    },
    ModelPart {
        asset_id: AssetId,
        part_id: String,
    },
    ModelAnchor {
        asset_id: AssetId,
        anchor_id: String,
    },
}

impl StableTargetRef {
    fn validate(&self) -> CoreResult<()> {
        let local_id = match self {
            Self::ComponentSubobject { subobject_id, .. } => Some(subobject_id),
            Self::ModelPart { part_id, .. } => Some(part_id),
            Self::ModelAnchor { anchor_id, .. } => Some(anchor_id),
            Self::Scene { .. } | Self::Layer { .. } | Self::Track { .. } | Self::Cue { .. } => None,
        };
        if let Some(local_id) = local_id {
            validate_identifier(local_id).map_err(|_| {
                rejected(
                    ErrorCode::ValidationFailed,
                    "semantic target local ids must be bounded ASCII identifiers",
                    "invalid_target_id",
                )
            })?;
        }
        Ok(())
    }
}

/// A query pinned to one Revision, scope, semantic key and contract version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticTargetQuery {
    pub revision_id: RevisionId,
    pub scope: SemanticTargetScope,
    pub key: SemanticTargetKey,
    pub contract_version: SemanticContractVersion,
    pub selection: SemanticTargetSelection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolveSemanticTargetRequest {
    pub query: SemanticTargetQuery,
    #[serde(default)]
    pub declarations: Vec<SemanticTargetDeclaration>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolveComponentSemanticTargetRequest {
    pub query: SemanticTargetQuery,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompareComponentSemanticVersionsRequest {
    pub pack_id: PackId,
    pub from_version: String,
    pub to_version: String,
}

impl CompareComponentSemanticVersionsRequest {
    pub fn validate(&self) -> CoreResult<()> {
        for version in [&self.from_version, &self.to_version] {
            if version.trim().is_empty() || version.len() > 128 {
                return Err(rejected(
                    ErrorCode::ValidationFailed,
                    "component semantic comparison versions must be non-empty bounded strings",
                    "invalid_semantic_version",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ComponentSemanticMappingChange {
    Changed {
        component_id: String,
        key: SemanticTargetKey,
        from_targets: Vec<String>,
        to_targets: Vec<String>,
    },
    Removed {
        component_id: String,
        key: SemanticTargetKey,
        from_targets: Vec<String>,
    },
    Added {
        component_id: String,
        key: SemanticTargetKey,
        to_targets: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentSemanticVersionDiff {
    pub pack_id: PackId,
    pub from_version: String,
    pub to_version: String,
    pub from_hash: ContentHash,
    pub to_hash: ContentHash,
    pub changes: Vec<ComponentSemanticMappingChange>,
    pub unchanged_count: usize,
}

impl SemanticTargetQuery {
    pub fn validate(&self) -> CoreResult<()> {
        self.key.validate()?;
        self.contract_version.validate()?;
        self.selection.validate()?;
        if self.scope.contract_kind() != self.contract_version.kind() {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "semantic query scope and contract version do not match",
                "scope_version_mismatch",
            ));
        }
        if let (
            SemanticTargetScope::Model { asset_id },
            SemanticContractVersion::ModelAsset {
                asset_id: version_asset_id,
                ..
            },
        ) = (&self.scope, &self.contract_version)
        {
            if asset_id != version_asset_id {
                return Err(rejected(
                    ErrorCode::ValidationFailed,
                    "semantic query model scope and model version do not match",
                    "scope_version_mismatch",
                ));
            }
        }
        Ok(())
    }
}

/// A reviewed component/model declaration that is transient and scoped to one
/// Revision. It is not a writable tag table or second semantic state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticTargetDeclaration {
    pub revision_id: RevisionId,
    pub scope: SemanticTargetScope,
    pub key: SemanticTargetKey,
    pub target: StableTargetRef,
    pub contract_version: SemanticContractVersion,
    pub source: String,
    #[serde(default)]
    pub locked: bool,
}

impl SemanticTargetDeclaration {
    pub fn validate(&self) -> CoreResult<()> {
        self.key.validate()?;
        self.contract_version.validate()?;
        self.target.validate()?;
        if self.source.trim().is_empty() || self.source.len() > 256 {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "semantic declaration source must be a non-empty bounded string",
                "invalid_source",
            ));
        }
        if self.scope.contract_kind() != self.contract_version.kind() {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "semantic declaration scope and contract version do not match",
                "scope_version_mismatch",
            ));
        }
        match (&self.scope, &self.target, &self.contract_version) {
            (
                SemanticTargetScope::Scene { .. },
                StableTargetRef::Scene { .. }
                | StableTargetRef::Layer { .. }
                | StableTargetRef::Track { .. }
                | StableTargetRef::Cue { .. },
                SemanticContractVersion::Revision,
            ) => {}
            (
                SemanticTargetScope::Component { instance_id },
                StableTargetRef::ComponentSubobject {
                    instance_id: target_instance_id,
                    ..
                },
                SemanticContractVersion::ComponentPack { .. },
            ) if instance_id == target_instance_id => {}
            (
                SemanticTargetScope::Model { asset_id },
                StableTargetRef::ModelPart {
                    asset_id: target_asset_id,
                    ..
                }
                | StableTargetRef::ModelAnchor {
                    asset_id: target_asset_id,
                    ..
                },
                SemanticContractVersion::ModelAsset {
                    asset_id: version_asset_id,
                    ..
                },
            ) if asset_id == target_asset_id && asset_id == version_asset_id => {}
            _ => {
                return Err(rejected(
                    ErrorCode::ValidationFailed,
                    "semantic declaration target does not belong to its scope",
                    "target_scope_mismatch",
                ));
            }
        }
        Ok(())
    }
}

/// A resolved stable target plus the declaration source used to locate it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticTargetMatch {
    pub target: StableTargetRef,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SemanticTargetResolution {
    Unique(SemanticTargetMatch),
    Multiple { matches: Vec<SemanticTargetMatch> },
}

/// Resolves one query purely from supplied declarations.
///
/// The resolver enforces uniqueness, explicit multi-select permission, the
/// caller's locked flag and deterministic ID ordering. Authorization checks
/// remain in Policy; a successful match never grants permission or establishes
/// a factual claim.
pub fn resolve_semantic_target(
    query: &SemanticTargetQuery,
    declarations: &[SemanticTargetDeclaration],
) -> CoreResult<SemanticTargetResolution> {
    query.validate()?;
    let mut targets: BTreeMap<StableTargetRef, String> = BTreeMap::new();
    for declaration in declarations {
        declaration.validate()?;
        if declaration.revision_id != query.revision_id
            || declaration.scope != query.scope
            || declaration.key != query.key
            || declaration.contract_version != query.contract_version
        {
            continue;
        }
        if declaration.locked {
            return Err(rejected(
                ErrorCode::ValidationFailed,
                "semantic target is locked",
                "target_locked",
            ));
        }
        targets
            .entry(declaration.target.clone())
            .and_modify(|source| {
                if declaration.source < *source {
                    source.clone_from(&declaration.source);
                }
            })
            .or_insert_with(|| declaration.source.clone());
    }
    if targets.is_empty() {
        return Err(rejected(
            ErrorCode::NotFound,
            "semantic target does not resolve in the requested revision, scope and contract version",
            "not_found",
        ));
    }
    if matches!(&query.selection, SemanticTargetSelection::Single) && targets.len() > 1 {
        return Err(CoreError::new(
            ErrorCode::ValidationFailed,
            "semantic target is ambiguous; select an explicit stable ID",
        )
        .with_stage("semantic.target")
        .with_details(serde_json::json!({
            "reason": "ambiguous",
            "count": targets.len(),
        })));
    }
    if let SemanticTargetSelection::Multiple { max_matches } = &query.selection {
        if targets.len() > *max_matches {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                "semantic target selection exceeds the contract limit",
            )
            .with_stage("semantic.target")
            .with_details(serde_json::json!({
                "reason": "selection_limit",
                "count": targets.len(),
                "max_matches": *max_matches,
            })));
        }
    }
    let matches: Vec<SemanticTargetMatch> = targets
        .into_iter()
        .map(|(target, source)| SemanticTargetMatch { target, source })
        .collect();
    if matches.len() == 1 {
        return Ok(SemanticTargetResolution::Unique(
            matches.into_iter().next().ok_or_else(|| {
                rejected(
                    ErrorCode::Internal,
                    "semantic target resolution lost its unique match",
                    "internal",
                )
            })?,
        ));
    }
    Ok(SemanticTargetResolution::Multiple { matches })
}

fn rejected(code: ErrorCode, message: &str, reason: &str) -> CoreError {
    CoreError::new(code, message)
        .with_stage("semantic.target")
        .with_details(serde_json::json!({ "reason": reason }))
}
