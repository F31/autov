//! Declarative component expansion templates.
//!
//! Templates are bounded to the existing 2D layer primitives (text, rectangle
//! and image) and numeric animations. Slot references can bind text, numeric
//! and asset slots; templates never carry scripts, expressions or network
//! access. The compiler resolves a template against a fixed instance to derive
//! layers, but the Revision keeps only the component instance.

use crate::component_pack::{ComponentSlotDefinition, ComponentSlotKind};
use crate::composition::{AnimationProperty, Color};
use crate::content::AssetRef;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::validate_identifier;
use crate::time::{compare_time, RationalTime};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentTemplate {
    #[serde(default)]
    pub layers: Vec<ComponentLayerTemplate>,
    #[serde(default)]
    pub animations: Vec<ComponentAnimationTemplate>,
}

impl ComponentTemplate {
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty() && self.animations.is_empty()
    }

    pub(crate) fn validate(
        &self,
        slots: &BTreeMap<&str, &ComponentSlotDefinition>,
    ) -> CoreResult<()> {
        let mut parents = BTreeMap::new();
        let mut subobjects = BTreeSet::new();
        for layer in &self.layers {
            validate_template_identifier(
                &layer.subobject_id,
                "invalid_template_subobject",
                "template layer subobjects must be bounded ASCII identifiers",
            )?;
            if !subobjects.insert(layer.subobject_id.as_str()) {
                return Err(template_error(
                    format!("duplicate template subobject {:?}", layer.subobject_id),
                    "duplicate_template_subobject",
                ));
            }
            if let Some(parent) = &layer.parent {
                if parent == &layer.subobject_id {
                    return Err(template_error(
                        format!(
                            "template layer {:?} cannot parent itself",
                            layer.subobject_id
                        ),
                        "self_parent_template_layer",
                    ));
                }
                parents.insert(layer.subobject_id.as_str(), parent.as_str());
            }
            layer.validate(slots)?;
        }
        for (subobject_id, parent_id) in &parents {
            if !subobjects.contains(parent_id) {
                return Err(template_error(
                    format!(
                        "template layer {:?} references unknown parent {:?}",
                        subobject_id, parent_id
                    ),
                    "unknown_template_parent",
                ));
            }
        }
        for layer in &self.layers {
            let mut seen = BTreeSet::new();
            let mut current = Some(layer.subobject_id.as_str());
            while let Some(subobject_id) = current {
                if !seen.insert(subobject_id) {
                    return Err(template_error(
                        format!(
                            "template layer hierarchy has a cycle at {:?}",
                            layer.subobject_id
                        ),
                        "template_layer_cycle",
                    ));
                }
                current = parents.get(subobject_id).copied();
            }
        }

        let mut animation_targets = BTreeSet::new();
        for animation in &self.animations {
            if !subobjects.contains(animation.target_subobject.as_str()) {
                return Err(template_error(
                    format!(
                        "component animation targets unknown subobject {:?}",
                        animation.target_subobject
                    ),
                    "unknown_animation_target",
                ));
            }
            if !animation_targets.insert((
                animation.target_subobject.as_str(),
                animation.property.as_str(),
            )) {
                return Err(template_error(
                    format!(
                        "component animation repeats target {:?} property {:?}",
                        animation.target_subobject,
                        animation.property.as_str()
                    ),
                    "duplicate_animation",
                ));
            }
            if animation.keyframes.is_empty() {
                return Err(template_error(
                    "component animations must declare at least one keyframe",
                    "empty_animation_keyframes",
                ));
            }
            for pair in animation.keyframes.windows(2) {
                pair[0].time.validate()?;
                pair[1].time.validate()?;
                if compare_time(pair[0].time, pair[1].time)? != Ordering::Less {
                    return Err(template_error(
                        "component animation keyframes must be strictly ordered by time",
                        "invalid_animation_keyframes",
                    ));
                }
            }
            if let Some(last) = animation.keyframes.last() {
                last.time.validate()?;
            }
            for keyframe in &animation.keyframes {
                check_number_binding(&keyframe.value, slots)?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentLayerTemplate {
    pub subobject_id: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub transform: ComponentTransformTemplate,
    #[serde(default = "default_opacity")]
    pub opacity: TemplateNumber,
    pub content: ComponentLayerContent,
}

impl ComponentLayerTemplate {
    fn validate(&self, slots: &BTreeMap<&str, &ComponentSlotDefinition>) -> CoreResult<()> {
        self.transform.validate(slots)?;
        check_number_binding(&self.opacity, slots)?;
        self.content.validate(slots)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentTransformTemplate {
    #[serde(default = "zero_number")]
    pub x: TemplateNumber,
    #[serde(default = "zero_number")]
    pub y: TemplateNumber,
    #[serde(default = "unit_number")]
    pub scale_x: TemplateNumber,
    #[serde(default = "unit_number")]
    pub scale_y: TemplateNumber,
    #[serde(default = "zero_number")]
    pub rotation_deg: TemplateNumber,
}

impl Default for ComponentTransformTemplate {
    fn default() -> Self {
        Self {
            x: zero_number(),
            y: zero_number(),
            scale_x: unit_number(),
            scale_y: unit_number(),
            rotation_deg: zero_number(),
        }
    }
}

impl ComponentTransformTemplate {
    fn validate(&self, slots: &BTreeMap<&str, &ComponentSlotDefinition>) -> CoreResult<()> {
        for value in [
            &self.x,
            &self.y,
            &self.scale_x,
            &self.scale_y,
            &self.rotation_deg,
        ] {
            check_number_binding(value, slots)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ComponentLayerContent {
    Text(ComponentTextTemplate),
    Rect(ComponentRectTemplate),
    Image(ComponentImageTemplate),
}

impl ComponentLayerContent {
    fn validate(&self, slots: &BTreeMap<&str, &ComponentSlotDefinition>) -> CoreResult<()> {
        match self {
            Self::Text(text) => text.validate(slots),
            Self::Rect(rect) => rect.validate(slots),
            Self::Image(image) => image.validate(slots),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentTextTemplate {
    pub text: TemplateText,
    pub font_family: String,
    #[serde(default)]
    pub font_fallbacks: Vec<String>,
    pub font_size: TemplateNumber,
    pub color: Color,
    #[serde(default)]
    pub max_width: Option<f32>,
    #[serde(default)]
    pub line_height: Option<f32>,
}

impl ComponentTextTemplate {
    fn validate(&self, slots: &BTreeMap<&str, &ComponentSlotDefinition>) -> CoreResult<()> {
        if self.font_family.trim().is_empty() {
            return Err(template_error(
                "component text layer requires a font family",
                "invalid_template_text",
            ));
        }
        if self
            .font_fallbacks
            .iter()
            .any(|family| family.trim().is_empty())
        {
            return Err(template_error(
                "component text layer font fallbacks must not be empty",
                "invalid_template_text",
            ));
        }
        if self
            .max_width
            .is_some_and(|width| !width.is_finite() || width <= 0.0)
        {
            return Err(template_error(
                "component text layer max_width must be positive and finite",
                "invalid_template_text",
            ));
        }
        if self
            .line_height
            .is_some_and(|height| !height.is_finite() || height <= 0.0)
        {
            return Err(template_error(
                "component text layer line_height must be positive and finite",
                "invalid_template_text",
            ));
        }
        check_text_binding(&self.text, slots)?;
        check_number_binding(&self.font_size, slots)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentRectTemplate {
    pub width: TemplateNumber,
    pub height: TemplateNumber,
    pub color: Color,
    #[serde(default)]
    pub corner_radius: f32,
}

impl ComponentRectTemplate {
    fn validate(&self, slots: &BTreeMap<&str, &ComponentSlotDefinition>) -> CoreResult<()> {
        check_number_binding(&self.width, slots)?;
        check_number_binding(&self.height, slots)?;
        if !self.corner_radius.is_finite() || self.corner_radius < 0.0 {
            return Err(template_error(
                "component rectangle corner_radius must be non-negative and finite",
                "invalid_template_rect",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentImageTemplate {
    pub asset: TemplateAsset,
    pub width: TemplateNumber,
    pub height: TemplateNumber,
}

impl ComponentImageTemplate {
    fn validate(&self, slots: &BTreeMap<&str, &ComponentSlotDefinition>) -> CoreResult<()> {
        check_asset_binding(&self.asset, slots)?;
        check_number_binding(&self.width, slots)?;
        check_number_binding(&self.height, slots)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentAnimationTemplate {
    pub target_subobject: String,
    pub property: AnimationProperty,
    pub keyframes: Vec<ComponentKeyframe>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentKeyframe {
    pub time: RationalTime,
    pub value: TemplateNumber,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TemplateText {
    Literal { value: String },
    Slot { name: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TemplateNumber {
    Literal { value: f64 },
    Slot { name: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TemplateAsset {
    Literal { asset: AssetRef },
    Slot { name: String },
}

fn check_text_binding(
    binding: &TemplateText,
    slots: &BTreeMap<&str, &ComponentSlotDefinition>,
) -> CoreResult<()> {
    if let TemplateText::Slot { name } = binding {
        check_slot_binding(name, ComponentSlotKind::Text, slots)?;
    }
    Ok(())
}

fn check_number_binding(
    binding: &TemplateNumber,
    slots: &BTreeMap<&str, &ComponentSlotDefinition>,
) -> CoreResult<()> {
    match binding {
        TemplateNumber::Literal { value } => {
            if !value.is_finite() {
                return Err(template_error(
                    "component template numbers must be finite",
                    "non_finite_template_number",
                ));
            }
        }
        TemplateNumber::Slot { name } => {
            check_slot_binding(name, ComponentSlotKind::Number, slots)?;
        }
    }
    Ok(())
}

fn check_asset_binding(
    binding: &TemplateAsset,
    slots: &BTreeMap<&str, &ComponentSlotDefinition>,
) -> CoreResult<()> {
    if let TemplateAsset::Slot { name } = binding {
        check_slot_binding(name, ComponentSlotKind::Asset, slots)?;
    }
    Ok(())
}

fn check_slot_binding(
    name: &str,
    expected: ComponentSlotKind,
    slots: &BTreeMap<&str, &ComponentSlotDefinition>,
) -> CoreResult<()> {
    let slot = slots.get(name).ok_or_else(|| {
        template_error(
            format!("component template binds unknown slot {name:?}"),
            "unknown_slot_binding",
        )
        .with_details(serde_json::json!({
            "reason": "unknown_slot_binding",
            "slot": name,
        }))
    })?;
    if slot.kind != expected {
        return Err(template_error(
            format!(
                "component template slot {name:?} must have kind {:?}",
                expected
            ),
            "slot_binding_kind_mismatch",
        )
        .with_details(serde_json::json!({
            "reason": "slot_binding_kind_mismatch",
            "slot": name,
        })));
    }
    if !slot.required && slot.default.is_none() {
        return Err(template_error(
            format!(
                "component template slot {name:?} is optional without a default and cannot be bound"
            ),
            "optional_slot_binding_without_default",
        )
        .with_details(serde_json::json!({
            "reason": "optional_slot_binding_without_default",
            "slot": name,
        })));
    }
    Ok(())
}

fn validate_template_identifier(value: &str, reason: &str, message: &str) -> CoreResult<()> {
    validate_identifier(value)
        .map_err(|_| template_error(message, reason))
        .map(|_| ())
}

fn zero_number() -> TemplateNumber {
    TemplateNumber::Literal { value: 0.0 }
}

fn unit_number() -> TemplateNumber {
    TemplateNumber::Literal { value: 1.0 }
}

fn default_opacity() -> TemplateNumber {
    TemplateNumber::Literal { value: 1.0 }
}

fn template_error(message: impl Into<String>, reason: &str) -> CoreError {
    CoreError::new(ErrorCode::ValidationFailed, message)
        .with_stage("component.template")
        .with_details(serde_json::json!({ "reason": reason }))
}
