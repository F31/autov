//! Pure-compute prerequisite sharing contracts (V093-C03).
//!
//! The compiler may merge two reviewed-recipe prerequisite declarations into
//! one node only when the permission domain, normative parameters, declared
//! input hashes, provider implementation and output contract are all equal and
//! the node performs only local pure computation. Side-effecting or unprovable
//! declarations are kept separately for conservative execution.

use crate::capability::{CapabilityId, ProviderBuild};
use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult};
use crate::ids::{NodeId, ProjectId, RevisionId, WorkspaceId};
use crate::plan::{EffectKind, NodeParameters, OutputContract};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const RECIPE_PREREQUISITE_SCHEMA_VERSION: u32 = 1;
pub const MAX_RECIPE_PREREQUISITES: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipePrerequisiteDeclaration {
    pub declaration_id: String,
    pub branch_ids: Vec<String>,
    pub capability: CapabilityId,
    pub parameters: NodeParameters,
    pub provider: ProviderBuild,
    pub output_contract: OutputContract,
    pub input_hashes: BTreeMap<String, ContentHash>,
    #[serde(default)]
    pub effects: BTreeSet<EffectKind>,
}

// Recipe manifest values are compared as reviewed declarations. NodeParameters
// does not derive Eq because render specs may carry floating-point values, but
// the structural equality used here is the reviewed declaration identity.
impl Eq for RecipePrerequisiteDeclaration {}

impl RecipePrerequisiteDeclaration {
    pub fn validate(&self) -> CoreResult<()> {
        if self.declaration_id.trim().is_empty() || self.declaration_id.len() > 128 {
            return Err(CoreError::validation(
                "prerequisite declaration requires a bounded declaration id",
            ));
        }
        if self.branch_ids.is_empty() || self.branch_ids.len() > 128 {
            return Err(CoreError::validation(
                "prerequisite declaration requires between one and 128 branch ids",
            ));
        }
        let mut branches = BTreeSet::new();
        for branch_id in &self.branch_ids {
            if branch_id.trim().is_empty()
                || branch_id.len() > 128
                || !branches.insert(branch_id.as_str())
            {
                return Err(CoreError::validation(
                    "prerequisite branch ids must be unique bounded non-empty strings",
                ));
            }
        }
        if self.parameters.capability() != self.capability {
            return Err(CoreError::validation(
                "prerequisite capability must match its node parameters",
            ));
        }
        if self.provider.provider_id.trim().is_empty()
            || self.provider.provider_id.len() > 128
            || self.provider.version.trim().is_empty()
            || self.provider.version.len() > 128
        {
            return Err(CoreError::validation(
                "prerequisite provider requires bounded id and version",
            ));
        }
        if self.input_hashes.len() > 256
            || self
                .input_hashes
                .keys()
                .any(|key| key.trim().is_empty() || key.len() > 128)
        {
            return Err(CoreError::validation(
                "prerequisite input hashes must be bounded named references",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipePrerequisiteShareRequest {
    pub schema_version: u32,
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub recipe_id: String,
    pub recipe_version: String,
    pub recipe_hash: ContentHash,
    pub rules_version: String,
    pub budget_units: u64,
    pub declarations: Vec<RecipePrerequisiteDeclaration>,
}

impl RecipePrerequisiteShareRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != RECIPE_PREREQUISITE_SCHEMA_VERSION {
            return Err(CoreError::validation(
                "recipe prerequisite schema version is not supported",
            ));
        }
        for (label, value) in [
            ("recipe_id", self.recipe_id.as_str()),
            ("recipe_version", self.recipe_version.as_str()),
            ("rules_version", self.rules_version.as_str()),
        ] {
            if value.trim().is_empty() || value.len() > 256 {
                return Err(CoreError::validation(format!(
                    "recipe prerequisite {label} must be a non-empty bounded string"
                )));
            }
        }
        if self.budget_units == 0 {
            return Err(CoreError::validation(
                "recipe prerequisite sharing requires a positive fixed budget",
            ));
        }
        if self.declarations.is_empty() || self.declarations.len() > MAX_RECIPE_PREREQUISITES {
            return Err(CoreError::validation(
                "recipe prerequisite declarations must be bounded and non-empty",
            ));
        }
        let mut ids = BTreeSet::new();
        for declaration in &self.declarations {
            declaration.validate()?;
            if !ids.insert(declaration.declaration_id.as_str()) {
                return Err(CoreError::validation(
                    "recipe prerequisite declaration ids must be unique",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompiledRecipePrerequisiteNode {
    pub node_id: NodeId,
    pub required_by: Vec<String>,
    pub source_declaration_ids: Vec<String>,
    pub shared: bool,
    pub pure_compute: bool,
    pub capability: CapabilityId,
    pub parameters: NodeParameters,
    pub provider: ProviderBuild,
    pub output_contract: OutputContract,
    pub input_hashes: BTreeMap<String, ContentHash>,
    pub effects: BTreeSet<EffectKind>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompiledRecipePrerequisites {
    pub schema_version: u32,
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub recipe_id: String,
    pub recipe_version: String,
    pub recipe_hash: ContentHash,
    pub rules_version: String,
    pub budget_units: u64,
    pub nodes: Vec<CompiledRecipePrerequisiteNode>,
    pub merged_declaration_count: u32,
    pub compiled_hash: ContentHash,
}

impl CompiledRecipePrerequisites {
    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != RECIPE_PREREQUISITE_SCHEMA_VERSION {
            return Err(CoreError::validation(
                "compiled prerequisite schema version is not supported",
            ));
        }
        if self.nodes.len() > MAX_RECIPE_PREREQUISITES {
            return Err(CoreError::validation(
                "compiled prerequisite nodes exceed the bounded count",
            ));
        }
        let mut ids = BTreeSet::new();
        for node in &self.nodes {
            if !ids.insert(node.node_id.as_str()) {
                return Err(CoreError::validation(
                    "compiled prerequisite node ids must be unique",
                ));
            }
            if node.required_by.is_empty() || node.source_declaration_ids.is_empty() {
                return Err(CoreError::validation(
                    "compiled prerequisite node requires branch and source declarations",
                ));
            }
            if node.parameters.capability() != node.capability {
                return Err(CoreError::validation(
                    "compiled prerequisite capability must match its node parameters",
                ));
            }
        }
        Ok(())
    }
}

/// Read-only request to compile the reviewed prerequisite declarations pinned
/// by one fixed Revision. The permission domain and fixed rules/budget come
/// from the caller and are not inferred from cached or observed state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionPrerequisiteRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub rules_version: String,
    pub budget_units: u64,
}

impl RevisionPrerequisiteRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.rules_version.trim().is_empty() || self.rules_version.len() > 256 {
            return Err(CoreError::validation(
                "revision prerequisite rules version must be a non-empty bounded string",
            ));
        }
        if self.budget_units == 0 {
            return Err(CoreError::validation(
                "revision prerequisite compilation requires a positive budget",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionPrerequisitePlanRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub rules_version: String,
    pub budget_units: u64,
    pub recipe_id: String,
    pub recipe_version: String,
    pub node_id: NodeId,
}

impl RevisionPrerequisitePlanRequest {
    pub fn revision_request(&self) -> RevisionPrerequisiteRequest {
        RevisionPrerequisiteRequest {
            workspace_id: self.workspace_id.clone(),
            project_id: self.project_id.clone(),
            revision_id: self.revision_id.clone(),
            rules_version: self.rules_version.clone(),
            budget_units: self.budget_units,
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        self.revision_request().validate()?;
        for (label, value) in [
            ("recipe_id", self.recipe_id.as_str()),
            ("recipe_version", self.recipe_version.as_str()),
        ] {
            if value.trim().is_empty() || value.len() > 256 {
                return Err(CoreError::validation(format!(
                    "revision prerequisite plan {label} must be a non-empty bounded string"
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionPrerequisites {
    pub revision_id: RevisionId,
    pub recipes: Vec<CompiledRecipePrerequisites>,
}

impl RevisionPrerequisites {
    pub fn validate(&self) -> CoreResult<()> {
        for recipe in &self.recipes {
            recipe.validate()?;
        }
        Ok(())
    }
}
