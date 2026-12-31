//! Reviewed M1 recipe manifest contract.
//!
//! A recipe is declarative and versioned. This first slice captures the
//! reviewed metadata used for candidate retrieval and binding; it carries no
//! executable payload and cannot submit an arbitrary DAG.

use crate::canonical::canonical_hash;
use crate::component::ComponentSlotValue;
use crate::content::{AssetRef, ContentHash};
use crate::error::{CoreError, CoreResult};
use crate::ids::{
    ComponentInstanceId, PackId, ProjectId, RevisionId, SceneId, TrackId, TrackItemId, WorkspaceId,
};
use crate::prerequisite::{RecipePrerequisiteDeclaration, MAX_RECIPE_PREREQUISITES};
use crate::project::CompositionCommand;
use crate::proposal::PreviewChangeResult;
use crate::time::RationalTime;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const RECIPE_SCHEMA_VERSION: u32 = 1;
pub const MAX_RECIPE_SCENES: usize = 128;
/// Explicit actor-scoped preference key whose value names a preferred recipe.
/// The preference only reorders ready candidates and never grants authority.
pub const PREFERRED_RECIPE_PREFERENCE_KEY: &str = "preferred_recipe";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeComponentPin {
    pub pack_id: PackId,
    pub version: String,
    pub component_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeBranchKind {
    Note,
    ExistingNarration,
}

impl Default for RecipeBranchKind {
    fn default() -> Self {
        Self::Note
    }
}

impl RecipeBranchKind {
    fn is_note(&self) -> bool {
        matches!(self, Self::Note)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeOptionalBranch {
    pub branch_id: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "RecipeBranchKind::is_note")]
    pub kind: RecipeBranchKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeBranchSelection {
    pub branch_id: String,
    pub asset: AssetRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeScene {
    /// Stable symbolic key inside the recipe, not a project SceneId.
    pub scene_key: String,
    pub duration: RationalTime,
    #[serde(default)]
    pub components: Vec<RecipeComponentPin>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeSelectionRequest {
    pub actor_id: String,
    pub scenario_tags: Vec<String>,
    pub available_inputs: Vec<String>,
    pub available_features: BTreeSet<String>,
}

impl RecipeSelectionRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation(
                "recipe selection requires a non-empty actor",
            ));
        }
        RecipeCandidateQuery {
            scenario_tags: self.scenario_tags.clone(),
            available_inputs: self.available_inputs.clone(),
            available_features: self.available_features.clone(),
        }
        .validate()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeSelection {
    pub selected: Option<RecipeCandidate>,
    pub preferred_recipe_id: Option<String>,
    pub preference_applied: bool,
    pub candidates: Vec<RecipeCandidate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipePlanRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub base_revision_id: RevisionId,
    pub scenario_tags: Vec<String>,
    pub available_inputs: Vec<String>,
    pub available_features: BTreeSet<String>,
    #[serde(default)]
    pub slot_assignments: Vec<RecipeSlotAssignment>,
    #[serde(default)]
    pub branch_selections: Vec<RecipeBranchSelection>,
}

impl RecipePlanRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation("recipe plan actor must not be empty"));
        }
        RecipeCandidateQuery {
            scenario_tags: self.scenario_tags.clone(),
            available_inputs: self.available_inputs.clone(),
            available_features: self.available_features.clone(),
        }
        .validate()?;
        RecipeSlotResolutionRequest {
            recipe_id: "pending-recipe".to_owned(),
            version: "pending-version".to_owned(),
            assignments: self.slot_assignments.clone(),
        }
        .validate()?;
        validate_branch_selections(&self.branch_selections)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipePlanOutcome {
    pub selection: RecipeSelection,
    pub slot_resolution: Option<RecipeSlotResolution>,
    pub proposal: Option<RecipeProposalPreview>,
    pub preparation: Option<RecipePreparationRequirements>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RecipePreparationRequirement {
    Input {
        name: String,
    },
    Feature {
        feature: String,
    },
    Component {
        pack_id: PackId,
        version: String,
        component_id: String,
    },
    Slot {
        pack_id: PackId,
        version: String,
        component_id: String,
        slot_name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipePreparationRequest {
    pub recipe_id: String,
    pub version: String,
    #[serde(default)]
    pub available_inputs: Vec<String>,
    #[serde(default)]
    pub available_features: BTreeSet<String>,
    #[serde(default)]
    pub slot_assignments: Vec<RecipeSlotAssignment>,
}

impl RecipePreparationRequest {
    pub fn validate(&self) -> CoreResult<()> {
        RecipeSlotResolutionRequest {
            recipe_id: self.recipe_id.clone(),
            version: self.version.clone(),
            assignments: self.slot_assignments.clone(),
        }
        .validate()?;
        let mut inputs = BTreeSet::new();
        for input in &self.available_inputs {
            if input.trim().is_empty()
                || input.len() > 128
                || input.chars().any(char::is_control)
                || !inputs.insert(input.as_str())
            {
                return Err(CoreError::validation(
                    "recipe preparation available inputs must be unique bounded strings",
                ));
            }
        }
        if self.available_features.iter().any(|feature| {
            feature.trim().is_empty()
                || feature.len() > 128
                || feature.chars().any(char::is_control)
        }) {
            return Err(CoreError::validation(
                "recipe preparation available features must be bounded non-empty strings",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipePreparationRequirements {
    pub recipe_id: String,
    pub version: String,
    pub recipe_hash: ContentHash,
    pub requirements: Vec<RecipePreparationRequirement>,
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
    /// Fixed reviewed scene topology. Empty means the recipe is declarative
    /// metadata only and cannot yet produce a Composition proposal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<RecipeScene>,
    #[serde(default)]
    pub optional_branches: Vec<RecipeOptionalBranch>,
    /// Optional reviewed pure-compute prerequisites referenced by recipe
    /// branches. They are compiled into shared execution nodes only when the
    /// fixed inputs, parameters, implementation and contract are provably equal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prerequisites: Vec<RecipePrerequisiteDeclaration>,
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
        if self.scenes.len() > MAX_RECIPE_SCENES {
            return Err(CoreError::validation(
                "recipe manifest exceeds the bounded scene count",
            ));
        }
        let mut scene_keys = BTreeSet::new();
        let mut used_components = BTreeSet::new();
        for scene in &self.scenes {
            crate::ids::validate_identifier(&scene.scene_key).map_err(|_| {
                CoreError::validation("recipe scene keys must be bounded ASCII identifiers")
            })?;
            if !scene_keys.insert(scene.scene_key.as_str()) {
                return Err(CoreError::validation(
                    "recipe manifest scene keys must be unique",
                ));
            }
            scene.duration.validate().map_err(|error| {
                CoreError::validation(format!("recipe scene duration: {error}"))
            })?;
            if scene.duration.ticks <= 0 {
                return Err(CoreError::validation(
                    "recipe scene duration must be positive",
                ));
            }
            for pin in &scene.components {
                let key = (
                    pin.pack_id.as_str(),
                    pin.version.as_str(),
                    pin.component_id.as_str(),
                );
                if !components.contains(&key) {
                    return Err(CoreError::validation(
                        "recipe scene references a component pin not declared by the recipe",
                    ));
                }
                if !used_components.insert(key) {
                    return Err(CoreError::validation(
                        "recipe component pins may be instantiated at most once across scenes",
                    ));
                }
            }
        }
        if !self.scenes.is_empty() && used_components != components {
            return Err(CoreError::validation(
                "recipe scenes must instantiate every declared component pin exactly once",
            ));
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
        if self.prerequisites.len() > MAX_RECIPE_PREREQUISITES {
            return Err(CoreError::validation(
                "recipe manifest exceeds the bounded prerequisite count",
            ));
        }
        let mut prerequisite_ids = BTreeSet::new();
        for prerequisite in &self.prerequisites {
            prerequisite.validate()?;
            if !prerequisite_ids.insert(prerequisite.declaration_id.as_str()) {
                return Err(CoreError::validation(
                    "recipe manifest prerequisite declaration ids must be unique",
                ));
            }
            for branch_id in &prerequisite.branch_ids {
                if !scene_keys.contains(branch_id.as_str())
                    && !branches.contains(branch_id.as_str())
                {
                    return Err(CoreError::validation(
                        "recipe prerequisite references an undeclared branch",
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn canonical_hash(&self) -> CoreResult<ContentHash> {
        self.validate()?;
        ContentHash::new(canonical_hash(self)?)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeProposalRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub base_revision_id: RevisionId,
    pub recipe_id: String,
    pub recipe_version: String,
    #[serde(default)]
    pub slot_assignments: Vec<RecipeSlotAssignment>,
    #[serde(default)]
    pub branch_selections: Vec<RecipeBranchSelection>,
}

impl RecipeProposalRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation(
                "recipe proposal actor must not be empty",
            ));
        }
        RecipeSlotResolutionRequest {
            recipe_id: self.recipe_id.clone(),
            version: self.recipe_version.clone(),
            assignments: self.slot_assignments.clone(),
        }
        .validate()?;
        validate_branch_selections(&self.branch_selections)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeProposalPreview {
    pub recipe_id: String,
    pub recipe_version: String,
    pub recipe_hash: ContentHash,
    pub proposal: PreviewChangeResult,
    pub commands: Vec<CompositionCommand>,
    pub scene_ids: Vec<SceneId>,
    pub component_instance_ids: Vec<ComponentInstanceId>,
    pub audio_track_ids: Vec<TrackId>,
    pub audio_item_ids: Vec<TrackItemId>,
}

fn validate_branch_selections(selections: &[RecipeBranchSelection]) -> CoreResult<()> {
    let mut branch_ids = BTreeSet::new();
    for selection in selections {
        if selection.branch_id.trim().is_empty()
            || selection.branch_id.len() > 128
            || selection.branch_id.chars().any(char::is_control)
            || !branch_ids.insert(selection.branch_id.as_str())
        {
            return Err(CoreError::validation(
                "recipe branch selections must have unique bounded branch ids",
            ));
        }
    }
    Ok(())
}
