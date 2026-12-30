//! Reviewed M1 recipe manifest contract.
//!
//! A recipe is declarative and versioned. This first slice captures the
//! reviewed metadata used for candidate retrieval and binding; it carries no
//! executable payload and cannot submit an arbitrary DAG.

use crate::canonical::canonical_hash;
use crate::component::ComponentSlotValue;
use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult};
use crate::ids::PackId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const RECIPE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeComponentPin {
    pub pack_id: PackId,
    pub version: String,
    pub component_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeOptionalBranch {
    pub branch_id: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeCandidateQuery {
    /// Scenario tags the requested goal is asking for.
    pub scenario_tags: Vec<String>,
    /// Inputs that are already available and legally reusable.
    pub available_inputs: Vec<String>,
    /// Capabilities available in the fixed capability snapshot.
    pub available_features: BTreeSet<String>,
}

impl RecipeCandidateQuery {
    pub fn validate(&self) -> CoreResult<()> {
        if self.scenario_tags.is_empty() {
            return Err(CoreError::validation(
                "recipe candidate query requires at least one scenario tag",
            ));
        }
        let mut tags = BTreeSet::new();
        for tag in &self.scenario_tags {
            if tag.trim().is_empty()
                || tag.len() > 128
                || tag.chars().any(char::is_control)
                || !tags.insert(tag.as_str())
            {
                return Err(CoreError::validation(
                    "recipe candidate query scenario tags must be unique bounded strings",
                ));
            }
        }
        let mut inputs = BTreeSet::new();
        for input in &self.available_inputs {
            if input.trim().is_empty()
                || input.len() > 128
                || input.chars().any(char::is_control)
                || !inputs.insert(input.as_str())
            {
                return Err(CoreError::validation(
                    "recipe candidate query available inputs must be unique bounded strings",
                ));
            }
        }
        if self.available_features.iter().any(|feature| {
            feature.trim().is_empty()
                || feature.len() > 128
                || feature.chars().any(char::is_control)
        }) {
            return Err(CoreError::validation(
                "recipe candidate query available features must be bounded non-empty strings",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeCandidate {
    pub manifest: RecipeManifest,
    pub content_hash: ContentHash,
    pub matched_scenario_tags: Vec<String>,
    pub missing_inputs: Vec<String>,
    pub unavailable_features: Vec<String>,
    pub missing_components: Vec<RecipeComponentPin>,
    pub ready: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeSlotAssignment {
    pub pack_id: PackId,
    pub version: String,
    pub component_id: String,
    pub slot_name: String,
    pub value: ComponentSlotValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeSlotResolutionRequest {
    pub recipe_id: String,
    pub version: String,
    #[serde(default)]
    pub assignments: Vec<RecipeSlotAssignment>,
}

impl RecipeSlotResolutionRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.recipe_id.trim().is_empty()
            || self.recipe_id.len() > 4096
            || self.version.trim().is_empty()
            || self.version.len() > 4096
        {
            return Err(CoreError::validation(
                "recipe slot resolution requires a bounded recipe id and version",
            ));
        }
        let mut seen = BTreeSet::new();
        for assignment in &self.assignments {
            for (label, value) in [
                ("version", assignment.version.as_str()),
                ("component_id", assignment.component_id.as_str()),
                ("slot_name", assignment.slot_name.as_str()),
            ] {
                if value.trim().is_empty()
                    || value.len() > 128
                    || value.chars().any(char::is_control)
                {
                    return Err(CoreError::validation(format!(
                        "recipe slot assignment {label} must be a bounded non-empty string"
                    )));
                }
            }
            assignment.value.validate()?;
            if !seen.insert((
                assignment.pack_id.as_str(),
                assignment.version.as_str(),
                assignment.component_id.as_str(),
                assignment.slot_name.as_str(),
            )) {
                return Err(CoreError::validation(
                    "recipe slot assignments must target each component slot once",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeComponentSlotBinding {
    pub component: RecipeComponentPin,
    pub slot_values: BTreeMap<String, ComponentSlotValue>,
    pub defaulted_slots: Vec<String>,
    pub missing_required_slots: Vec<String>,
    pub ready: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeSlotResolution {
    pub recipe_id: String,
    pub version: String,
    pub recipe_hash: ContentHash,
    pub components: Vec<RecipeComponentSlotBinding>,
    pub ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeManifest {
    pub schema_version: u32,
    pub recipe_id: String,
    pub version: String,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub scenario_tags: Vec<String>,
    #[serde(default)]
    pub required_inputs: Vec<String>,
    #[serde(default)]
    pub allowed_features: BTreeSet<String>,
    #[serde(default)]
    pub components: Vec<RecipeComponentPin>,
    #[serde(default)]
    pub optional_branches: Vec<RecipeOptionalBranch>,
}

impl RecipeManifest {
    pub fn from_json_bytes(bytes: &[u8]) -> CoreResult<Self> {
        if bytes.len() > 1024 * 1024 {
            return Err(CoreError::validation(
                "recipe manifest exceeds the local manifest limit",
            ));
        }
        let manifest: Self = serde_json::from_slice(bytes)
            .map_err(|error| CoreError::validation(format!("recipe manifest JSON: {error}")))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != RECIPE_SCHEMA_VERSION {
            return Err(CoreError::validation(
                "recipe manifest schema version is not supported",
            ));
        }
        for (label, value) in [
            ("recipe_id", self.recipe_id.as_str()),
            ("version", self.version.as_str()),
            ("title", self.title.as_str()),
            ("summary", self.summary.as_str()),
        ] {
            if value.trim().is_empty() || value.len() > 4096 {
                return Err(CoreError::validation(format!(
                    "recipe manifest {label} must be a non-empty bounded string"
                )));
            }
        }
        if self.scenario_tags.is_empty() {
            return Err(CoreError::validation(
                "recipe manifest requires at least one scenario tag",
            ));
        }
        let mut tags = BTreeSet::new();
        for tag in &self.scenario_tags {
            if tag.trim().is_empty() || tag.len() > 128 || !tags.insert(tag.as_str()) {
                return Err(CoreError::validation(
                    "recipe manifest scenario tags must be unique bounded strings",
                ));
            }
        }
        let mut inputs = BTreeSet::new();
        for input in &self.required_inputs {
            if input.trim().is_empty() || input.len() > 128 || !inputs.insert(input.as_str()) {
                return Err(CoreError::validation(
                    "recipe manifest required inputs must be unique bounded strings",
                ));
            }
        }
        if self.allowed_features.iter().any(|feature| {
            feature.trim().is_empty() || feature.len() > 128 || feature.contains('\0')
        }) {
            return Err(CoreError::validation(
                "recipe manifest allowed features must be bounded non-empty strings",
            ));
        }
        let mut components = BTreeSet::new();
        for component in &self.components {
            if component.version.trim().is_empty()
                || component.version.len() > 128
                || component.component_id.trim().is_empty()
                || component.component_id.len() > 128
                || !components.insert((
                    component.pack_id.as_str(),
                    component.version.as_str(),
                    component.component_id.as_str(),
                ))
            {
                return Err(CoreError::validation(
                    "recipe manifest component pins must be complete and unique",
                ));
            }
        }
        let mut branches = BTreeSet::new();
        for branch in &self.optional_branches {
            if branch.branch_id.trim().is_empty()
                || branch.branch_id.len() > 128
                || branch.description.trim().is_empty()
                || branch.description.len() > 4096
                || !branches.insert(branch.branch_id.as_str())
            {
                return Err(CoreError::validation(
                    "recipe manifest optional branches must be complete and unique",
                ));
            }
        }
        Ok(())
    }

    pub fn canonical_hash(&self) -> CoreResult<ContentHash> {
        self.validate()?;
        ContentHash::new(canonical_hash(self)?)
    }
}
