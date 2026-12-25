//! Versioned TemplatePack manifest contract.
//!
//! Template packs are declarative and reuse reviewed Component slot/template
//! primitives. They are separate from ComponentPackManifest so the canonical
//! hash of already registered component packs never changes.

use crate::canonical::canonical_hash;
use crate::capability::FontResource;
use crate::component_pack::{
    ComponentPackLicense, ComponentSlotDefinition, MAX_COMPONENT_PACK_MANIFEST_BYTES,
};
use crate::component_template::ComponentTemplate;
use crate::content::{AssetRef, ContentHash};
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::PackId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const TEMPLATE_PACK_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplatePackPin {
    pub pack_id: PackId,
    pub version: String,
    pub template_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateAspectRatio {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplatePackManifest {
    pub schema_version: u32,
    pub pack_id: PackId,
    pub version: String,
    pub license: ComponentPackLicense,
    #[serde(default)]
    pub allowed_features: BTreeSet<String>,
    pub aspect_ratios: Vec<TemplateAspectRatio>,
    pub slots: Vec<ComponentSlotDefinition>,
    pub layout: ComponentTemplate,
    pub fonts: Vec<FontResource>,
    #[serde(default)]
    pub assets: Vec<AssetRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<AssetRef>,
}

impl TemplatePackManifest {
    pub fn from_json_bytes(bytes: &[u8]) -> CoreResult<Self> {
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_COMPONENT_PACK_MANIFEST_BYTES {
            return Err(CoreError::new(
                ErrorCode::InvalidInput,
                "template pack manifest exceeds the local registration limit",
            )
            .with_stage("template.pack"));
        }
        let manifest: Self = serde_json::from_slice(bytes).map_err(|error| {
            CoreError::validation(format!(
                "template pack manifest JSON could not be parsed: {error}"
            ))
            .with_stage("template.pack")
        })?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != TEMPLATE_PACK_SCHEMA_VERSION {
            return Err(CoreError::new(
                ErrorCode::UnsupportedSchemaVersion,
                format!(
                    "template pack schema version {} is not supported; expected {}",
                    self.schema_version, TEMPLATE_PACK_SCHEMA_VERSION
                ),
            )
            .with_stage("template.pack"));
        }
        if self.version.trim().is_empty()
            || self.version.len() > 64
            || self.version.chars().any(|value| value.is_control())
        {
            return Err(CoreError::validation(
                "template pack version must be a non-empty bounded string",
            ));
        }
        self.license.validate()?;
        for feature in &self.allowed_features {
            crate::ids::validate_identifier(feature).map_err(|_| {
                CoreError::validation(
                    "template pack features must be bounded ASCII identifiers",
                )
            })?;
        }
        if self.aspect_ratios.is_empty() {
            return Err(CoreError::validation(
                "template pack must declare at least one aspect ratio",
            ));
        }
        let mut ratios = BTreeSet::new();
        for ratio in &self.aspect_ratios {
            if ratio.width == 0 || ratio.height == 0 || !ratios.insert((ratio.width, ratio.height))
            {
                return Err(CoreError::validation(
                    "template pack aspect ratios must be positive and unique",
                ));
            }
        }
        let mut slot_names = BTreeSet::new();
        for slot in &self.slots {
            if !slot_names.insert(slot.name.as_str()) {
                return Err(CoreError::validation(format!(
                    "template pack repeats slot {:?}",
                    slot.name
                )));
            }
            slot.validate()?;
        }
        if self.layout.is_empty() {
            return Err(CoreError::validation(
                "template pack layout must declare at least one layer",
            ));
        }
        let slot_map = self
            .slots
            .iter()
            .map(|slot| (slot.name.as_str(), slot))
            .collect();
        self.layout.validate(&slot_map)?;
        if self.fonts.is_empty() {
            return Err(CoreError::validation(
                "template pack must declare at least one font",
            ));
        }
        for font in &self.fonts {
            if font.family.trim().is_empty() || font.path.trim().is_empty() {
                return Err(CoreError::validation(
                    "template pack font family and path must not be empty",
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
