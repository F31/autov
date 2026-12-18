//! Declarative component expansion templates.
//!
//! Templates are bounded to the existing 2D layer primitives (text, rectangle
//! and image), numeric animations and two controlled dataset bindings (bar
//! chart and text list). Slot references can bind text, numeric and asset slots;
//! dataset bindings reference stable-keyed columns on one fixed snapshot.
//! Templates never carry scripts, expressions or network access. The compiler
//! resolves a template against a fixed instance and resolved snapshots to derive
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

pub const MAX_COMPONENT_DATASET_ROWS: u32 = 64;
pub const MAX_COMPONENT_DATASET_TEXT_BYTES: u32 = 4096;
pub const MAX_COMPONENT_DATASET_COLUMN_NAME_BYTES: usize = 128;
pub const MAX_COMPONENT_DATASET_UNIT_BYTES: usize = 64;
pub const MAX_ISO_STACK_PLATES: u32 = 8;
pub const ISO_STACK_ROTATION_DEG: f32 = 45.0;
pub const ISO_STACK_SCALE_Y: f32 = 0.577_350_26;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentTemplate {
    #[serde(default)]
    pub layers: Vec<ComponentLayerTemplate>,
    #[serde(default)]
    pub animations: Vec<ComponentAnimationTemplate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset: Option<ComponentDatasetTemplate>,
}

impl ComponentTemplate {
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty() && self.animations.is_empty() && self.dataset.is_none()
    }

    pub fn subobject_ids(&self) -> Vec<&str> {
        let mut ids = self
            .layers
            .iter()
            .map(|layer| layer.subobject_id.as_str())
            .collect::<Vec<_>>();
        if let Some(dataset) = &self.dataset {
            ids.extend(dataset.subobject_ids());
        }
        ids
    }

    pub(crate) fn validate(
        &self,
        slots: &BTreeMap<&str, &ComponentSlotDefinition>,
        iso_stack_allowed: bool,
    ) -> CoreResult<()> {
        let mut parents = BTreeMap::new();
        let mut subobjects = BTreeSet::new();
        let mut static_subobjects = BTreeSet::new();
        let mut iso_stacks = BTreeSet::new();
        for layer in &self.layers {
            validate_template_identifier(
                &layer.subobject_id,
                "invalid_template_subobject",
                "template layer subobjects must be bounded ASCII identifiers",
            )?;
            if !subobjects.insert(layer.subobject_id.as_str())
                || !static_subobjects.insert(layer.subobject_id.as_str())
            {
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
            if matches!(layer.content, ComponentLayerContent::IsoStack(_)) {
                if !iso_stack_allowed {
                    return Err(template_error(
                        format!(
                            "template layer {:?} uses an isometric stack but the pack schema version is legacy",
                            layer.subobject_id
                        ),
                        "isometric_stack_not_allowed_in_legacy_schema",
                    ));
                }
                if layer.parent.is_some() {
                    return Err(template_error(
                        format!(
                            "isometric stack template layer {:?} must not declare a parent",
                            layer.subobject_id
                        ),
                        "isometric_stack_parent_unsupported",
                    ));
                }
                iso_stacks.insert(layer.subobject_id.as_str());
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
            if iso_stacks.contains(parent_id) {
                return Err(template_error(
                    format!(
                        "template layer {:?} cannot be parented to an isometric stack",
                        subobject_id
                    ),
                    "isometric_stack_child_unsupported",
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
        if let Some(dataset) = &self.dataset {
            dataset.validate()?;
            for subobject_id in dataset.subobject_ids() {
                validate_template_identifier(
                    subobject_id,
                    "invalid_template_subobject",
                    "dataset template subobjects must be bounded ASCII identifiers",
                )?;
                if !subobjects.insert(subobject_id) {
                    return Err(template_error(
                        format!("duplicate template subobject {subobject_id:?}"),
                        "duplicate_template_subobject",
                    ));
                }
            }
        }

        validate_animation_templates(
            &self.animations,
            &static_subobjects,
            self.dataset.as_ref(),
            &iso_stacks,
            slots,
        )?;
        Ok(())
    }
}

pub(crate) fn validate_animation_templates(
    animations: &[ComponentAnimationTemplate],
    static_subobjects: &BTreeSet<&str>,
    dataset: Option<&ComponentDatasetTemplate>,
    non_animatable_subobjects: &BTreeSet<&str>,
    slots: &BTreeMap<&str, &ComponentSlotDefinition>,
) -> CoreResult<()> {
    let dataset_targets = dataset
        .map(ComponentDatasetTemplate::subobject_ids)
        .unwrap_or_default();
    let mut animation_targets = BTreeSet::new();
    for animation in animations {
        if !static_subobjects.contains(animation.target_subobject.as_str()) {
            let targets_dataset = dataset_targets.contains(&animation.target_subobject.as_str());
            return Err(template_error(
                format!(
                    "component animation targets unknown subobject {:?}",
                    animation.target_subobject
                ),
                if targets_dataset {
                    "dataset_animation_unsupported"
                } else {
                    "unknown_animation_target"
                },
            ));
        }
        if non_animatable_subobjects.contains(animation.target_subobject.as_str()) {
            return Err(template_error(
                format!(
                    "component animation target {:?} is an isometric stack and cannot be animated as one layer",
                    animation.target_subobject
                ),
                "isometric_stack_animation_unsupported",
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
    IsoStack(ComponentIsoStackTemplate),
}

impl ComponentLayerContent {
    fn validate(&self, slots: &BTreeMap<&str, &ComponentSlotDefinition>) -> CoreResult<()> {
        match self {
            Self::Text(text) => text.validate(slots),
            Self::Rect(rect) => rect.validate(slots),
            Self::Image(image) => image.validate(slots),
            Self::IsoStack(stack) => stack.validate(slots),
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
pub struct ComponentIsoStackTemplate {
    pub plate_count: TemplateNumber,
    pub plate_width: TemplateNumber,
    pub plate_height: TemplateNumber,
    #[serde(default = "default_iso_stack_gap")]
    pub plate_gap: TemplateNumber,
    pub color: Color,
}

fn default_iso_stack_gap() -> TemplateNumber {
    TemplateNumber::Literal { value: 0.0 }
}

impl ComponentIsoStackTemplate {
    fn validate(&self, slots: &BTreeMap<&str, &ComponentSlotDefinition>) -> CoreResult<()> {
        for binding in [
            &self.plate_count,
            &self.plate_width,
            &self.plate_height,
            &self.plate_gap,
        ] {
            check_number_binding(binding, slots)?;
        }
        if let TemplateNumber::Literal { value } = &self.plate_count {
            if !value.is_finite()
                || value.fract() != 0.0
                || *value < 1.0
                || *value > MAX_ISO_STACK_PLATES as f64
            {
                return Err(template_error(
                    format!(
                        "isometric stack plate_count must be an integer from 1 to {MAX_ISO_STACK_PLATES}"
                    ),
                    "invalid_isometric_stack_template",
                ));
            }
        }
        for (name, binding, positive) in [
            ("plate_width", &self.plate_width, true),
            ("plate_height", &self.plate_height, true),
            ("plate_gap", &self.plate_gap, false),
        ] {
            if let TemplateNumber::Literal { value } = binding {
                let invalid = !value.is_finite()
                    || if positive {
                        *value <= 0.0
                    } else {
                        *value < 0.0
                    };
                if invalid {
                    return Err(template_error(
                        format!(
                            "isometric stack {name} must be finite and {}",
                            if positive { "positive" } else { "non-negative" }
                        ),
                        "invalid_isometric_stack_template",
                    ));
                }
            }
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
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ComponentDatasetTemplate {
    BarChart(ComponentDatasetBarChartTemplate),
    TextList(ComponentDatasetTextListTemplate),
}

impl ComponentDatasetTemplate {
    fn validate(&self) -> CoreResult<()> {
        match self {
            Self::BarChart(chart) => chart.validate(),
            Self::TextList(list) => list.validate(),
        }
    }

    pub fn subobject_ids(&self) -> Vec<&str> {
        match self {
            Self::BarChart(chart) => {
                let mut ids = vec![chart.bar_subobject_id.as_str()];
                if let Some(label) = &chart.label {
                    ids.push(label.subobject_id.as_str());
                }
                ids
            }
            Self::TextList(list) => vec![list.text_subobject_id.as_str()],
        }
    }
}

/// Bounded bar chart bound to one stable-keyed dataset snapshot. Rows keep the
/// snapshot order; bar height is normalized against the largest non-negative
/// value with an explicit zero baseline. No row may be synthesized or clamped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentDatasetBarChartTemplate {
    pub key_column: String,
    pub value_column: String,
    #[serde(default)]
    pub unit: Option<String>,
    pub max_rows: u32,
    pub bar_subobject_id: String,
    #[serde(default)]
    pub origin_x: f32,
    #[serde(default)]
    pub baseline_y: f32,
    pub bar_width: f32,
    pub bar_gap: f32,
    pub max_height: f32,
    pub bar_color: Color,
    #[serde(default)]
    pub label: Option<ComponentDatasetLabelTemplate>,
}

impl ComponentDatasetBarChartTemplate {
    fn validate(&self) -> CoreResult<()> {
        validate_dataset_column_reference(&self.key_column, "bar chart key column")?;
        validate_dataset_column_reference(&self.value_column, "bar chart value column")?;
        if let Some(unit) = &self.unit {
            validate_dataset_unit(unit)?;
        }
        validate_dataset_max_rows(self.max_rows)?;
        validate_template_identifier(
            &self.bar_subobject_id,
            "invalid_template_subobject",
            "dataset template subobjects must be bounded ASCII identifiers",
        )?;
        validate_finite_f32(self.origin_x, "bar chart origin_x")?;
        validate_finite_f32(self.baseline_y, "bar chart baseline_y")?;
        if !self.bar_width.is_finite() || self.bar_width <= 0.0 {
            return Err(template_error(
                "bar chart bar_width must be positive and finite",
                "invalid_dataset_template_geometry",
            ));
        }
        if !self.bar_gap.is_finite() || self.bar_gap < 0.0 {
            return Err(template_error(
                "bar chart bar_gap must be non-negative and finite",
                "invalid_dataset_template_geometry",
            ));
        }
        if !self.max_height.is_finite() || self.max_height <= 0.0 {
            return Err(template_error(
                "bar chart max_height must be positive and finite",
                "invalid_dataset_template_geometry",
            ));
        }
        if let Some(label) = &self.label {
            validate_template_identifier(
                &label.subobject_id,
                "invalid_template_subobject",
                "dataset template subobjects must be bounded ASCII identifiers",
            )?;
            if label.subobject_id == self.bar_subobject_id {
                return Err(template_error(
                    "bar chart label must use a different subobject than the bar",
                    "duplicate_dataset_template_subobject",
                ));
            }
            validate_dataset_column_reference(&label.column, "bar chart label column")?;
            validate_finite_f32(label.offset_x, "bar chart label offset_x")?;
            validate_finite_f32(label.offset_y, "bar chart label offset_y")?;
            label.style.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentDatasetLabelTemplate {
    pub subobject_id: String,
    pub column: String,
    #[serde(default)]
    pub offset_x: f32,
    #[serde(default)]
    pub offset_y: f32,
    pub style: ComponentDatasetTextStyle,
}

/// Bounded vertical text list bound to one stable-keyed dataset snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentDatasetTextListTemplate {
    pub key_column: String,
    pub text_column: String,
    pub max_rows: u32,
    pub text_subobject_id: String,
    #[serde(default)]
    pub origin_x: f32,
    #[serde(default)]
    pub origin_y: f32,
    pub row_height: f32,
    pub style: ComponentDatasetTextStyle,
}

impl ComponentDatasetTextListTemplate {
    fn validate(&self) -> CoreResult<()> {
        validate_dataset_column_reference(&self.key_column, "text list key column")?;
        validate_dataset_column_reference(&self.text_column, "text list text column")?;
        validate_dataset_max_rows(self.max_rows)?;
        validate_template_identifier(
            &self.text_subobject_id,
            "invalid_template_subobject",
            "dataset template subobjects must be bounded ASCII identifiers",
        )?;
        validate_finite_f32(self.origin_x, "text list origin_x")?;
        validate_finite_f32(self.origin_y, "text list origin_y")?;
        if !self.row_height.is_finite() || self.row_height <= 0.0 {
            return Err(template_error(
                "text list row_height must be positive and finite",
                "invalid_dataset_template_geometry",
            ));
        }
        self.style.validate()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentDatasetTextStyle {
    pub font_family: String,
    #[serde(default)]
    pub font_fallbacks: Vec<String>,
    pub font_size: f32,
    pub color: Color,
    #[serde(default)]
    pub max_width: Option<f32>,
    #[serde(default)]
    pub line_height: Option<f32>,
    pub max_text_bytes: u32,
}

impl ComponentDatasetTextStyle {
    fn validate(&self) -> CoreResult<()> {
        if self.font_family.trim().is_empty() {
            return Err(template_error(
                "dataset text style requires a font family",
                "invalid_dataset_text_style",
            ));
        }
        if self
            .font_fallbacks
            .iter()
            .any(|family| family.trim().is_empty())
        {
            return Err(template_error(
                "dataset text style font fallbacks must not be empty",
                "invalid_dataset_text_style",
            ));
        }
        if !self.font_size.is_finite() || self.font_size <= 0.0 {
            return Err(template_error(
                "dataset text style font_size must be positive and finite",
                "invalid_dataset_text_style",
            ));
        }
        if self
            .max_width
            .is_some_and(|width| !width.is_finite() || width <= 0.0)
        {
            return Err(template_error(
                "dataset text style max_width must be positive and finite",
                "invalid_dataset_text_style",
            ));
        }
        if self
            .line_height
            .is_some_and(|height| !height.is_finite() || height <= 0.0)
        {
            return Err(template_error(
                "dataset text style line_height must be positive and finite",
                "invalid_dataset_text_style",
            ));
        }
        if self.max_text_bytes == 0 || self.max_text_bytes > MAX_COMPONENT_DATASET_TEXT_BYTES {
            return Err(template_error(
                format!(
                    "dataset text style max_text_bytes must be in 1..={MAX_COMPONENT_DATASET_TEXT_BYTES}"
                ),
                "invalid_dataset_text_style",
            ));
        }
        Ok(())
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

fn validate_dataset_column_reference(value: &str, field: &str) -> CoreResult<()> {
    if value.trim().is_empty()
        || value.len() > MAX_COMPONENT_DATASET_COLUMN_NAME_BYTES
        || value.chars().any(char::is_control)
    {
        return Err(template_error(
            format!("{field} must be a non-empty bounded name without control characters"),
            "invalid_dataset_column_reference",
        ));
    }
    Ok(())
}

fn validate_dataset_unit(unit: &str) -> CoreResult<()> {
    if unit.trim().is_empty()
        || unit.len() > MAX_COMPONENT_DATASET_UNIT_BYTES
        || unit.chars().any(char::is_control)
    {
        return Err(template_error(
            "dataset unit must be a non-empty bounded string without control characters",
            "invalid_dataset_unit",
        ));
    }
    Ok(())
}

fn validate_dataset_max_rows(max_rows: u32) -> CoreResult<()> {
    if max_rows == 0 || max_rows > MAX_COMPONENT_DATASET_ROWS {
        return Err(template_error(
            format!("dataset template max_rows must be in 1..={MAX_COMPONENT_DATASET_ROWS}"),
            "invalid_dataset_max_rows",
        ));
    }
    Ok(())
}

fn validate_finite_f32(value: f32, field: &str) -> CoreResult<()> {
    if !value.is_finite() {
        return Err(template_error(
            format!("{field} must be finite"),
            "invalid_dataset_template_geometry",
        ));
    }
    Ok(())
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
