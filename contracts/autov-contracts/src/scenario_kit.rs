//! Versioned ScenarioKit manifest contract.
//!
//! A kit is a declarative bundle of pinned templates/components, reviewed
//! knowledge/recipes and example assets. It has no executable payload and is
//! kept separate from ComponentPack to preserve existing pack hashes.

use crate::canonical::canonical_hash;
use crate::component_pack::{ComponentPackLicense, MAX_COMPONENT_PACK_MANIFEST_BYTES};
use crate::content::{AssetRef, ContentHash};
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{KnowledgeEntryId, PackId};
use crate::template_pack::TemplatePackPin;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const SCENARIO_KIT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentPackPin {
    pub pack_id: PackId,
    pub version: String,
    pub component_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipePackRef {
    pub recipe_id: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillPackRef {
    pub skill_id: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioKitManifest {
    pub schema_version: u32,
    pub pack_id: PackId,
    pub version: String,
    pub license: ComponentPackLicense,
    #[serde(default)]
    pub allowed_features: BTreeSet<String>,
    #[serde(default)]
    pub templates: Vec<TemplatePackPin>,
    #[serde(default)]
    pub components: Vec<ComponentPackPin>,
    #[serde(default)]
    pub knowledge_refs: Vec<KnowledgeEntryId>,
    #[serde(default)]
    pub skills: Vec<SkillPackRef>,
    #[serde(default)]
    pub recipes: Vec<RecipePackRef>,
    #[serde(default)]
    pub review_rule_refs: Vec<KnowledgeEntryId>,
    #[serde(default)]
    pub examples: Vec<AssetRef>,
}

impl ScenarioKitManifest {
    pub fn from_json_bytes(bytes: &[u8]) -> CoreResult<Self> {
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_COMPONENT_PACK_MANIFEST_BYTES {
            return Err(CoreError::new(
                ErrorCode::InvalidInput,
                "scenario kit manifest exceeds the local registration limit",
            )
            .with_stage("scenario.kit"));
        }
        let manifest: Self = serde_json::from_slice(bytes).map_err(|error| {
            CoreError::validation(format!(
                "scenario kit manifest JSON could not be parsed: {error}"
            ))
            .with_stage("scenario.kit")
        })?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != SCENARIO_KIT_SCHEMA_VERSION {
            return Err(CoreError::new(
                ErrorCode::UnsupportedSchemaVersion,
                format!(
                    "scenario kit schema version {} is not supported; expected {}",
                    self.schema_version, SCENARIO_KIT_SCHEMA_VERSION
                ),
            )
            .with_stage("scenario.kit"));
        }
        if self.version.trim().is_empty()
            || self.version.len() > 64
            || self.version.chars().any(|value| value.is_control())
        {
            return Err(CoreError::validation(
                "scenario kit version must be a non-empty bounded string",
            ));
        }
        self.license.validate()?;
        for feature in &self.allowed_features {
            crate::ids::validate_identifier(feature).map_err(|_| {
                CoreError::validation("scenario kit features must be bounded ASCII identifiers")
            })?;
        }
        if self.templates.is_empty() && self.components.is_empty() {
            return Err(CoreError::validation(
                "scenario kit must reference at least one template or component",
            ));
        }
        let mut template_refs = BTreeSet::new();
        for template in &self.templates {
            if template.version.trim().is_empty()
                || template.template_id.trim().is_empty()
                || !template_refs.insert((
                    template.pack_id.clone(),
                    template.version.clone(),
                    template.template_id.clone(),
                ))
            {
                return Err(CoreError::validation(
                    "scenario kit template pins must be complete and unique",
                ));
            }
        }
        let mut component_refs = BTreeSet::new();
        for component in &self.components {
            if component.version.trim().is_empty()
                || component.component_id.trim().is_empty()
                || !component_refs.insert((
                    component.pack_id.clone(),
                    component.version.clone(),
                    component.component_id.clone(),
                ))
            {
                return Err(CoreError::validation(
                    "scenario kit component pins must be complete and unique",
                ));
            }
        }
        if self.knowledge_refs.len() != self.knowledge_refs.iter().collect::<BTreeSet<_>>().len()
            || self.review_rule_refs.len()
                != self.review_rule_refs.iter().collect::<BTreeSet<_>>().len()
        {
            return Err(CoreError::validation(
                "scenario kit knowledge references must be unique",
            ));
        }
        let mut recipe_refs = BTreeSet::new();
        for recipe in &self.recipes {
            if recipe.recipe_id.trim().is_empty()
                || recipe.version.trim().is_empty()
                || !recipe_refs.insert((recipe.recipe_id.clone(), recipe.version.clone()))
            {
                return Err(CoreError::validation(
                    "scenario kit recipe refs must be complete and unique",
                ));
            }
        }
        let mut skill_refs = BTreeSet::new();
        for skill in &self.skills {
            if skill.skill_id.trim().is_empty()
                || skill.version.trim().is_empty()
                || !skill_refs.insert((skill.skill_id.clone(), skill.version.clone()))
            {
                return Err(CoreError::validation(
                    "scenario kit skill refs must be complete and unique",
                ));
            }
        }
        Ok(())
    }

    pub fn canonical_hash(&self) -> CoreResult<ContentHash> {
        self.validate()?;
        ContentHash::new(canonical_hash(self)?)
    }

    pub fn validate_readiness(&self) -> CoreResult<()> {
        self.validate()?;
        if self.components.is_empty() {
            return Err(CoreError::validation(
                "scenario kit readiness requires at least one bounded component",
            ));
        }
        if self.recipes.is_empty() {
            return Err(CoreError::validation(
                "scenario kit readiness requires at least one fixed recipe",
            ));
        }
        if self.skills.is_empty() {
            return Err(CoreError::validation(
                "scenario kit readiness requires a reviewed skill/playbook",
            ));
        }
        if self.review_rule_refs.is_empty() {
            return Err(CoreError::validation(
                "scenario kit readiness requires check rule references",
            ));
        }
        if self.examples.is_empty() {
            return Err(CoreError::validation(
                "scenario kit readiness requires at least one example asset",
            ));
        }
        Ok(())
    }
}
