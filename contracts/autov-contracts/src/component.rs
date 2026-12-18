//! Component-instance facts stored in the Composition IR.
//!
//! This is the minimal reviewed-pack instance contract. It records which
//! component pack and scene an instance belongs to, its stable subobject IDs,
//! typed slot values and an optional dataset reference. The compiler derives
//! layers from the pinned pack template and the fixed dataset snapshot; the
//! Revision stores only the instance. Schema-permitted manual subobject
//! overrides are stored on the instance and override derived properties
//! without persisting an independent expanded tree. The 2D renderer rejects
//! an unexpanded RenderSpec instead of silently dropping component instances.

use crate::composition::{Color, Transform};
use crate::content::{AssetRef, ContentHash};
use crate::editability::ComponentEditOperation;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{validate_identifier, ComponentInstanceId, PackId, SceneId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_COMPONENT_PACK_VERSION_BYTES: usize = 128;
pub const MAX_COMPONENT_SLOT_TEXT_BYTES: usize = 64 * 1024;
pub const MAX_COMPONENT_OVERRIDE_TEXT_BYTES: usize = 64 * 1024;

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_override: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation_intent: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub manual_override: BTreeMap<String, ComponentManualOverride>,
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
        if let Some(style_id) = &self.style_override {
            validate_component_identifier(
                style_id,
                "invalid_component_style_override",
                "component style override must be a bounded ASCII identifier",
            )?;
        }
        if let Some(intent_id) = &self.animation_intent {
            validate_component_identifier(
                intent_id,
                "invalid_component_animation_intent",
                "component animation intent must be a bounded ASCII identifier",
            )?;
        }
        for (subobject_id, manual) in &self.manual_override {
            validate_component_identifier(
                subobject_id,
                "invalid_component_override_subobject",
                "component override subobjects must be bounded ASCII identifiers",
            )?;
            if !stable_subobjects.contains(subobject_id.as_str()) {
                return Err(rejected(
                    &format!("component override references undeclared subobject {subobject_id:?}"),
                    "component_override_unknown_subobject",
                ));
            }
            manual.validate()?;
        }
        Ok(())
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ComponentOverrideProperty {
    Transform,
    Opacity,
    Text,
    Color,
    Width,
    Height,
    CornerRadius,
    Asset,
}

impl ComponentOverrideProperty {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Transform => "transform",
            Self::Opacity => "opacity",
            Self::Text => "text",
            Self::Color => "color",
            Self::Width => "width",
            Self::Height => "height",
            Self::CornerRadius => "corner_radius",
            Self::Asset => "asset",
        }
    }

    pub const fn edit_operation(self) -> ComponentEditOperation {
        match self {
            Self::Transform => ComponentEditOperation::OverrideTransform,
            Self::Opacity => ComponentEditOperation::OverrideOpacity,
            Self::Text => ComponentEditOperation::OverrideText,
            Self::Color => ComponentEditOperation::OverrideColor,
            Self::Width => ComponentEditOperation::OverrideWidth,
            Self::Height => ComponentEditOperation::OverrideHeight,
            Self::CornerRadius => ComponentEditOperation::OverrideCornerRadius,
            Self::Asset => ComponentEditOperation::OverrideAsset,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ComponentOverrideValue {
    Transform { transform: Transform },
    Opacity { opacity: f32 },
    Text { text: String },
    Color { color: Color },
    Width { width: f32 },
    Height { height: f32 },
    CornerRadius { corner_radius: f32 },
    Asset { asset: AssetRef },
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComponentManualOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<AssetRef>,
}

impl ComponentManualOverride {
    pub fn is_empty(&self) -> bool {
        self.transform.is_none()
            && self.opacity.is_none()
            && self.text.is_none()
            && self.color.is_none()
            && self.width.is_none()
            && self.height.is_none()
            && self.corner_radius.is_none()
            && self.asset.is_none()
    }

    pub fn properties(&self) -> BTreeSet<ComponentOverrideProperty> {
        let mut properties = BTreeSet::new();
        if self.transform.is_some() {
            properties.insert(ComponentOverrideProperty::Transform);
        }
        if self.opacity.is_some() {
            properties.insert(ComponentOverrideProperty::Opacity);
        }
        if self.text.is_some() {
            properties.insert(ComponentOverrideProperty::Text);
        }
        if self.color.is_some() {
            properties.insert(ComponentOverrideProperty::Color);
        }
        if self.width.is_some() {
            properties.insert(ComponentOverrideProperty::Width);
        }
        if self.height.is_some() {
            properties.insert(ComponentOverrideProperty::Height);
        }
        if self.corner_radius.is_some() {
            properties.insert(ComponentOverrideProperty::CornerRadius);
        }
        if self.asset.is_some() {
            properties.insert(ComponentOverrideProperty::Asset);
        }
        properties
    }

    pub fn set(
        &mut self,
        property: ComponentOverrideProperty,
        value: ComponentOverrideValue,
    ) -> CoreResult<()> {
        let mut candidate = self.clone();
        match (property, value) {
            (
                ComponentOverrideProperty::Transform,
                ComponentOverrideValue::Transform { transform },
            ) => {
                candidate.transform = Some(transform);
            }
            (ComponentOverrideProperty::Opacity, ComponentOverrideValue::Opacity { opacity }) => {
                candidate.opacity = Some(opacity);
            }
            (ComponentOverrideProperty::Text, ComponentOverrideValue::Text { text }) => {
                candidate.text = Some(text);
            }
            (ComponentOverrideProperty::Color, ComponentOverrideValue::Color { color }) => {
                candidate.color = Some(color);
            }
            (ComponentOverrideProperty::Width, ComponentOverrideValue::Width { width }) => {
                candidate.width = Some(width);
            }
            (ComponentOverrideProperty::Height, ComponentOverrideValue::Height { height }) => {
                candidate.height = Some(height);
            }
            (
                ComponentOverrideProperty::CornerRadius,
                ComponentOverrideValue::CornerRadius { corner_radius },
            ) => {
                candidate.corner_radius = Some(corner_radius);
            }
            (ComponentOverrideProperty::Asset, ComponentOverrideValue::Asset { asset }) => {
                candidate.asset = Some(asset);
            }
            _ => {
                return Err(rejected(
                    &format!(
                        "component override value does not match property {:?}",
                        property
                    ),
                    "component_override_value_mismatch",
                ));
            }
        }
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    pub fn clear(&mut self, property: ComponentOverrideProperty) -> bool {
        match property {
            ComponentOverrideProperty::Transform => self.transform.take().is_some(),
            ComponentOverrideProperty::Opacity => self.opacity.take().is_some(),
            ComponentOverrideProperty::Text => self.text.take().is_some(),
            ComponentOverrideProperty::Color => self.color.take().is_some(),
            ComponentOverrideProperty::Width => self.width.take().is_some(),
            ComponentOverrideProperty::Height => self.height.take().is_some(),
            ComponentOverrideProperty::CornerRadius => self.corner_radius.take().is_some(),
            ComponentOverrideProperty::Asset => self.asset.take().is_some(),
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.is_empty() {
            return Err(rejected(
                "component override must set at least one property",
                "empty_component_override",
            ));
        }
        if let Some(transform) = &self.transform {
            if ![
                transform.x,
                transform.y,
                transform.scale_x,
                transform.scale_y,
                transform.rotation_deg,
            ]
            .iter()
            .all(|value| value.is_finite())
                || transform.scale_x == 0.0
                || transform.scale_y == 0.0
            {
                return Err(rejected(
                    "component transform overrides must be finite with non-zero scale",
                    "invalid_component_override",
                ));
            }
        }
        if let Some(opacity) = self.opacity {
            if !opacity.is_finite() || !(0.0..=1.0).contains(&opacity) {
                return Err(rejected(
                    "component opacity overrides must be finite and in 0..=1",
                    "invalid_component_override",
                ));
            }
        }
        if let Some(text) = &self.text {
            if text.len() > MAX_COMPONENT_OVERRIDE_TEXT_BYTES {
                return Err(rejected(
                    "component text override exceeds the bounded text limit",
                    "component_override_text_too_long",
                ));
            }
        }
        for size in [self.width, self.height] {
            if size.is_some_and(|value| !value.is_finite() || value < 0.0) {
                return Err(rejected(
                    "component width/height overrides must be non-negative and finite",
                    "invalid_component_override",
                ));
            }
        }
        if self
            .corner_radius
            .is_some_and(|value| !value.is_finite() || value < 0.0)
        {
            return Err(rejected(
                "component corner radius overrides must be non-negative and finite",
                "invalid_component_override",
            ));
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
