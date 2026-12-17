//! Component-instance facts stored in the Composition IR.
//!
//! This is the minimal reviewed-pack instance contract. It records which
//! component pack and scene an instance belongs to, its stable subobject IDs,
//! typed slot values and an optional dataset reference. The compiler derives
//! layers from the pinned pack template and the fixed dataset snapshot; the
//! Revision stores only the instance. Manual subobject overrides and detach
//! remain separate work, and the 2D renderer rejects an unexpanded RenderSpec
//! instead of silently dropping component instances.

use crate::content::{AssetRef, ContentHash};
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{validate_identifier, ComponentInstanceId, PackId, SceneId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_COMPONENT_PACK_VERSION_BYTES: usize = 128;
pub const MAX_COMPONENT_SLOT_TEXT_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComponentInstance {
    pub instance_id: ComponentInstanceId,
    pub scene_id: SceneId,
    pub component_id: String,
    pub pack_id: PackId,
    pub pack_version: String,
    pub pack_hash: ContentHash,
    pub stable_subobject_ids: Vec<String>,
    #[serde(default)]
    pub slot_values: BTreeMap<String, ComponentSlotValue>,
    #[serde(default)]
    pub data_ref: Option<AssetRef>,
}

impl ComponentInstance {
    pub fn validate(&self) -> CoreResult<()> {
        validate_component_identifier(
            &self.component_id,
            "invalid_component_id",
            "component id must be a bounded ASCII identifier",
        )?;
        if self.pack_version.trim().is_empty()
            || self.pack_version.len() > MAX_COMPONENT_PACK_VERSION_BYTES
        {
            return Err(rejected(
                "component pack version must be a non-empty bounded string",
                "invalid_pack_version",
            ));
        }
        let mut stable_subobjects = BTreeSet::new();
        for subobject_id in &self.stable_subobject_ids {
            validate_component_identifier(
                subobject_id,
                "invalid_stable_subobject",
                "stable subobject ids must be bounded ASCII identifiers",
            )?;
            if !stable_subobjects.insert(subobject_id.as_str()) {
                return Err(rejected(
                    "stable subobject ids must be unique inside one component instance",
                    "duplicate_stable_subobject",
                ));
            }
        }
        for (slot_name, value) in &self.slot_values {
            validate_component_identifier(
                slot_name,
                "invalid_slot_name",
                "slot names must be bounded ASCII identifiers",
            )?;
            value.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ComponentSlotValue {
    Text { text: String },
    Number { value: f64 },
    Boolean { value: bool },
    Asset { asset: AssetRef },
}

impl ComponentSlotValue {
    pub(crate) fn validate(&self) -> CoreResult<()> {
        match self {
            Self::Text { text } => {
                if text.len() > MAX_COMPONENT_SLOT_TEXT_BYTES {
                    return Err(rejected(
                        "component slot text exceeds the bounded text limit",
                        "slot_text_too_long",
                    ));
                }
            }
            Self::Number { value } => {
                if !value.is_finite() {
                    return Err(rejected(
                        "component slot numbers must be finite",
                        "slot_number_not_finite",
                    ));
                }
            }
            Self::Boolean { .. } | Self::Asset { .. } => {}
        }
        Ok(())
    }
}

fn validate_component_identifier(value: &str, reason: &str, message: &str) -> CoreResult<()> {
    validate_identifier(value)
        .map_err(|_| rejected(message, reason))
        .map(|_| ())
}

fn rejected(message: &str, reason: &str) -> CoreError {
    CoreError::new(ErrorCode::ValidationFailed, message)
        .with_stage("composition.component")
        .with_details(serde_json::json!({ "reason": reason }))
}
