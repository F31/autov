//! Reviewed component-pack manifest and slot-schema contract.
//!
//! A manifest is declarative metadata: pack identity, license, allowed
//! features, component definitions, stable subobjects, semantic declarations
//! and typed slot schemas. It contains no executable code. Its canonical hash
//! is the pack identity pinned by a [`ComponentInstance`]. Registration,
//! installation and review evidence are recorded by the owning Content store
//! through the trusted local channel; this module only validates and derives
//! pure values.

use crate::canonical::canonical_hash;
use crate::component::{
    ComponentInstance, ComponentManualOverride, ComponentOverrideProperty, ComponentSlotValue,
    MAX_COMPONENT_PACK_VERSION_BYTES, MAX_COMPONENT_SLOT_TEXT_BYTES,
};
use crate::component_template::{
    validate_animation_templates, ComponentAnimationTemplate, ComponentLayerContent,
    ComponentTemplate, TemplateAsset, TemplateNumber, TemplateText,
};
use crate::composition::Color;
use crate::content::{AssetRef, ContentHash};
use crate::editability::{ComponentEditOperation, ComponentEditability, EditabilityLevel};
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{validate_identifier, ComponentInstanceId, PackId, SceneId};
use crate::illustration::{IllustrationKind, FEATURE_2_5D};
use crate::semantic_source::{
    validate_component_semantics, ComponentPackSemanticManifest, ComponentSemanticDefinition,
    ComponentSemanticEntry,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const COMPONENT_PACK_SCHEMA_VERSION: u32 = 7;
pub const MAX_COMPONENT_PACK_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_COMPONENT_PACK_LICENSE_ID_BYTES: usize = 128;
pub const MAX_COMPONENT_PACK_LICENSE_NOTICE_BYTES: usize = 4096;
pub const MAX_COMPONENT_SLOT_NUMBER_UNIT_BYTES: usize = 64;
pub const MAX_COMPONENT_PACK_REVIEW_REF_BYTES: usize = 256;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentPackManifest {
    pub schema_version: u32,
    pub pack_id: PackId,
    pub version: String,
    pub license: ComponentPackLicense,
    #[serde(default)]
    pub allowed_features: BTreeSet<String>,
    pub components: Vec<ComponentDefinition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentPackLicense {
    pub identifier: String,
    #[serde(default)]
    pub notice: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentPackUpgradeDiff {
    pub from_version: String,
    pub to_version: String,
    pub added_components: Vec<String>,
    pub removed_components: Vec<String>,
    pub changed_components: Vec<String>,
    pub added_features: Vec<String>,
    pub removed_features: Vec<String>,
    pub license_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentDefinition {
    pub component_id: String,
    pub stable_subobjects: Vec<String>,
    #[serde(default)]
    pub semantics: Vec<ComponentSemanticEntry>,
    #[serde(default)]
    pub slots: Vec<ComponentSlotDefinition>,
    #[serde(default, skip_serializing_if = "ComponentTemplate::is_empty")]
    pub template: ComponentTemplate,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editability: Option<ComponentEditability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub illustration: Option<IllustrationKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<ComponentStyleDefinition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub animation_intents: Vec<ComponentAnimationIntentDefinition>,
    #[serde(default)]
    pub required_features: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentStyleDefinition {
    pub style_id: String,
    #[serde(default)]
    pub overrides: BTreeMap<String, ComponentStyleOverride>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentStyleOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
}

impl ComponentStyleOverride {
    pub fn is_empty(&self) -> bool {
        self.color.is_none() && self.opacity.is_none()
    }

    pub fn properties(&self) -> BTreeSet<ComponentOverrideProperty> {
        let mut properties = BTreeSet::new();
        if self.color.is_some() {
            properties.insert(ComponentOverrideProperty::Color);
        }
        if self.opacity.is_some() {
            properties.insert(ComponentOverrideProperty::Opacity);
        }
        properties
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentAnimationIntentDefinition {
    pub intent_id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub animations: Vec<ComponentAnimationTemplate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentSlotKind {
    Text,
    Number,
    Boolean,
    Asset,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentSlotDefinition {
    pub name: String,
    pub kind: ComponentSlotKind,
    pub required: bool,
    #[serde(default)]
    pub max_text_bytes: Option<u32>,
    #[serde(default)]
    pub minimum: Option<f64>,
    #[serde(default)]
    pub maximum: Option<f64>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub default: Option<ComponentSlotValue>,
}

/// Slot values after applying one component's reviewed defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedComponentSlotValues {
    pub slot_values: BTreeMap<String, ComponentSlotValue>,
    pub defaulted_slots: Vec<String>,
    pub missing_required_slots: Vec<String>,
}

/// Immutable Content registration record for one reviewed pack manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisteredComponentPack {
    pub manifest: ComponentPackManifest,
    pub content_hash: ContentHash,
    pub review_ref: String,
    pub registered_at_ms: i64,
    #[serde(default)]
    pub lifecycle_state: crate::pack_lifecycle::CapabilityPackLifecycleState,
    #[serde(default)]
    pub lifecycle_updated_at_ms: i64,
}

impl ComponentPackManifest {
    pub fn from_json_bytes(bytes: &[u8]) -> CoreResult<Self> {
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_COMPONENT_PACK_MANIFEST_BYTES {
            return Err(CoreError::new(
                ErrorCode::InvalidInput,
                "component pack manifest exceeds the local registration limit",
            )
            .with_stage("component.pack"));
        }
        let manifest: Self = serde_json::from_slice(bytes).map_err(|error| {
            CoreError::validation(format!(
                "component pack manifest JSON could not be parsed: {error}"
            ))
            .with_stage("component.pack")
        })?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Declarative upgrade diff. It is intentionally pure: applying a
    /// migration to a Revision must still be an explicit command/new Revision.
    pub fn upgrade_diff(&self, next: &Self) -> CoreResult<ComponentPackUpgradeDiff> {
        self.validate()?;
        next.validate()?;
        if self.pack_id != next.pack_id {
            return Err(CoreError::validation(
                "component pack upgrade diff requires the same pack_id",
            ));
        }
        let old = self
            .components
            .iter()
            .map(|component| (component.component_id.as_str(), component))
            .collect::<std::collections::BTreeMap<_, _>>();
        let new = next
            .components
            .iter()
            .map(|component| (component.component_id.as_str(), component))
            .collect::<std::collections::BTreeMap<_, _>>();
        let added_components = new
            .keys()
            .filter(|id| !old.contains_key(*id))
            .map(|id| (*id).to_owned())
            .collect();
        let removed_components = old
            .keys()
            .filter(|id| !new.contains_key(*id))
            .map(|id| (*id).to_owned())
            .collect();
        let changed_components = old
            .iter()
            .filter_map(|(id, component)| {
                new.get(id)
                    .filter(|candidate| *candidate != component)
                    .map(|_| (*id).to_owned())
            })
            .collect();
        Ok(ComponentPackUpgradeDiff {
            from_version: self.version.clone(),
            to_version: next.version.clone(),
            added_components,
            removed_components,
            changed_components,
            added_features: next
                .allowed_features
                .difference(&self.allowed_features)
                .cloned()
                .collect(),
            removed_features: self
                .allowed_features
                .difference(&next.allowed_features)
                .cloned()
                .collect(),
            license_changed: self.license != next.license,
        })
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != COMPONENT_PACK_SCHEMA_VERSION {
            return Err(pack_error(
                ErrorCode::UnsupportedSchemaVersion,
                format!(
                    "component pack schema version {} is not supported; expected {}",
                    self.schema_version, COMPONENT_PACK_SCHEMA_VERSION
                ),
                "unsupported_schema_version",
            ));
        }
        if self.version.trim().is_empty()
            || self.version.len() > MAX_COMPONENT_PACK_VERSION_BYTES
            || contains_control(&self.version)
        {
            return Err(validation_error(
                "component pack version must be a non-empty bounded string",
                "invalid_pack_version",
            ));
        }
        self.license.validate()?;
        for feature in &self.allowed_features {
            validate_pack_identifier(
                feature,
                "invalid_feature",
                "component pack features must be bounded ASCII identifiers",
            )?;
        }
        if self.components.is_empty() {
            return Err(validation_error(
                "component pack must declare at least one component",
                "empty_component_list",
            ));
        }
        let mut component_ids = BTreeSet::new();
        for component in &self.components {
            validate_pack_identifier(
                &component.component_id,
                "invalid_component_id",
                "component id must be a bounded ASCII identifier",
            )?;
            if !component_ids.insert(component.component_id.as_str()) {
                return Err(validation_error(
                    "component ids must be unique inside one pack",
                    "duplicate_component_id",
                ));
            }
            validate_component_semantics(
                &component.component_id,
                &component.stable_subobjects,
                &component.semantics,
            )?;
            component.validate_slots()?;
            component.validate_template()?;
            component.validate_editability()?;
            component.validate_styles_and_intents()?;
            component.validate_illustration()?;
            for feature in &component.required_features {
                validate_pack_identifier(
                    feature,
                    "invalid_feature",
                    "component pack features must be bounded ASCII identifiers",
                )?;
                if !self.allowed_features.contains(feature) {
                    return Err(validation_error(
                        format!(
                            "component {} requires feature {:?} which the pack does not allow",
                            component.component_id, feature
                        ),
                        "feature_not_allowed",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Canonical identity of the declarative manifest. The hash covers the
    /// pack version, license, allowed features, components, semantics, slot
    /// schemas, expansion templates, dataset bindings and editability
    /// declarations. It does not assert that external payload bytes exist.
    pub fn content_hash(&self) -> CoreResult<ContentHash> {
        self.validate()?;
        self.canonical_hash()
    }

    pub fn component(&self, component_id: &str) -> Option<&ComponentDefinition> {
        self.components
            .iter()
            .find(|component| component.component_id == component_id)
    }

    /// Validates supplied slot values against one component declaration and
    /// fills reviewed defaults. Missing required slots without defaults are
    /// returned as structured gaps rather than silently fabricated values.
    pub fn resolve_component_slot_values(
        &self,
        component_id: &str,
        supplied: &BTreeMap<String, ComponentSlotValue>,
    ) -> CoreResult<ResolvedComponentSlotValues> {
        let component = self.component(component_id).ok_or_else(|| {
            pack_error(
                ErrorCode::NotFound,
                format!(
                    "component {component_id} is not declared by pack {}@{}",
                    self.pack_id, self.version
                ),
                "unknown_component",
            )
        })?;
        let slots = component
            .slots
            .iter()
            .map(|slot| (slot.name.as_str(), slot))
            .collect::<BTreeMap<_, _>>();
        for (name, value) in supplied {
            let slot = slots.get(name.as_str()).ok_or_else(|| {
                slot_error(
                    format!(
                        "component {} does not declare slot {:?}",
                        component.component_id, name
                    ),
                    "unknown_slot",
                    name,
                )
            })?;
            slot.validate_value(value)?;
        }
        let mut slot_values = BTreeMap::new();
        let mut defaulted_slots = Vec::new();
        let mut missing_required_slots = Vec::new();
        for slot in &component.slots {
            if let Some(value) = supplied.get(&slot.name) {
                slot_values.insert(slot.name.clone(), value.clone());
            } else if let Some(default) = &slot.default {
                slot_values.insert(slot.name.clone(), default.clone());
                defaulted_slots.push(slot.name.clone());
            } else if slot.required {
                missing_required_slots.push(slot.name.clone());
            }
        }
        Ok(ResolvedComponentSlotValues {
            slot_values,
            defaulted_slots,
            missing_required_slots,
        })
    }

    /// Projects the manifest into the existing transient semantic view.
    pub fn semantic_manifest(&self) -> CoreResult<ComponentPackSemanticManifest> {
        self.validate()?;
        Ok(ComponentPackSemanticManifest {
            pack_id: self.pack_id.clone(),
            version: self.version.clone(),
            hash: self.canonical_hash()?,
            components: self
                .components
                .iter()
                .map(|component| ComponentSemanticDefinition {
                    component_id: component.component_id.clone(),
                    stable_subobjects: component.stable_subobjects.clone(),
                    semantics: component.semantics.clone(),
                })
                .collect(),
        })
    }

    /// Validates an instance against this reviewed manifest.
    pub fn validate_instance(&self, instance: &ComponentInstance) -> CoreResult<()> {
        self.validate()?;
        self.validate_instance_validated(instance)
    }

    fn validate_instance_validated(&self, instance: &ComponentInstance) -> CoreResult<()> {
        instance.validate()?;
        let expected_hash = self.canonical_hash()?;
        if instance.pack_id != self.pack_id
            || instance.pack_version != self.version
            || instance.pack_hash != expected_hash
        {
            return Err(validation_error(
                "component instance pack pin does not match the reviewed pack manifest",
                "pack_binding_mismatch",
            ));
        }
        let component = self.component(&instance.component_id).ok_or_else(|| {
            pack_error(
                ErrorCode::NotFound,
                format!(
                    "component {} is not declared by pack {}@{}",
                    instance.component_id, self.pack_id, self.version
                ),
                "unknown_component",
            )
        })?;
        let declared = component
            .stable_subobjects
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        let actual = instance
            .stable_subobject_ids
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        if declared != actual {
            return Err(validation_error(
                format!(
                    "component instance {} stable subobjects do not match component {}",
                    instance.instance_id, component.component_id
                ),
                "stable_subobject_mismatch",
            ));
        }
        component.validate_slot_values(&instance.slot_values)?;
        let style = match &instance.style_override {
            Some(style_id) => Some(component.style_definition(style_id).ok_or_else(|| {
                validation_error(
                    format!(
                        "component instance {} selects unknown style {style_id:?}",
                        instance.instance_id
                    ),
                    "component_style_override_unknown",
                )
            })?),
            None => None,
        };
        let animations = component
            .effective_animations(instance.animation_intent.as_deref())
            .ok_or_else(|| {
                validation_error(
                    format!(
                        "component instance {} selects unknown animation intent {:?}",
                        instance.instance_id, instance.animation_intent
                    ),
                    "component_animation_intent_unknown",
                )
            })?;
        if let Some(style) = style {
            component.validate_style_override(style, animations)?;
        }
        component.validate_manual_overrides(&instance.manual_override, animations)
    }

    fn canonical_hash(&self) -> CoreResult<ContentHash> {
        ContentHash::new(canonical_hash(self)?)
    }
}

impl ComponentPackLicense {
    pub(crate) fn validate(&self) -> CoreResult<()> {
        if self.identifier.trim().is_empty()
            || self.identifier.len() > MAX_COMPONENT_PACK_LICENSE_ID_BYTES
            || contains_control(&self.identifier)
        {
            return Err(validation_error(
                "component pack license identifier must be a non-empty bounded string",
                "invalid_license",
            ));
        }
        if let Some(notice) = &self.notice {
            if notice.trim().is_empty()
                || notice.len() > MAX_COMPONENT_PACK_LICENSE_NOTICE_BYTES
                || contains_control(notice)
            {
                return Err(validation_error(
                    "component pack license notice must be a non-empty bounded string",
                    "invalid_license_notice",
                ));
            }
        }
        Ok(())
    }
}

impl ComponentDefinition {
    fn validate_template(&self) -> CoreResult<()> {
        if self.template.is_empty() {
            return Err(validation_error(
                format!(
                    "component {} must declare an expansion template",
                    self.component_id
                ),
                "empty_component_template",
            ));
        }
        let slots = self
            .slots
            .iter()
            .map(|slot| (slot.name.as_str(), slot))
            .collect::<BTreeMap<_, _>>();
        self.template.validate(&slots)?;
        let template_subobjects = self
            .template
            .subobject_ids()
            .into_iter()
            .collect::<BTreeSet<_>>();
        let declared = self
            .stable_subobjects
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        if template_subobjects != declared {
            return Err(validation_error(
                format!(
                    "component {} template layers must match its declared stable subobjects",
                    self.component_id
                ),
                "template_subobject_mismatch",
            ));
        }
        Ok(())
    }

    fn validate_slots(&self) -> CoreResult<()> {
        let mut slot_names = BTreeSet::new();
        for slot in &self.slots {
            validate_pack_identifier(
                &slot.name,
                "invalid_slot_name",
                "component slot names must be bounded ASCII identifiers",
            )?;
            if !slot_names.insert(slot.name.as_str()) {
                return Err(validation_error(
                    format!("duplicate component slot {:?}", slot.name),
                    "duplicate_slot",
                ));
            }
            slot.validate()?;
        }
        Ok(())
    }

    fn validate_editability(&self) -> CoreResult<()> {
        let Some(editability) = &self.editability else {
            return Err(validation_error(
                format!(
                    "component {} must declare editability in the current pack schema",
                    self.component_id
                ),
                "missing_component_editability",
            ));
        };
        editability.validate()?;
        for operation in &editability.operations {
            if !self.supports_edit_operation(*operation) {
                return Err(validation_error(
                    format!(
                        "component {} declares edit operation {:?} that its template cannot support",
                        self.component_id, operation
                    ),
                    "editability_operation_unsupported",
                ));
            }
        }
        Ok(())
    }

    fn supports_edit_operation(&self, operation: ComponentEditOperation) -> bool {
        match operation {
            ComponentEditOperation::SetSlot => !self.slots.is_empty(),
            // Data binding is an editable instance operation even when the
            // current template has no data binding; the compiler still rejects
            // a data_ref that the template cannot expand.
            ComponentEditOperation::SetDataRef => true,
            ComponentEditOperation::SetStyleOverride => !self.styles.is_empty(),
            ComponentEditOperation::SetAnimationIntent => !self.animation_intents.is_empty(),
            ComponentEditOperation::OverrideTransform => !self.template.layers.is_empty(),
            ComponentEditOperation::OverrideOpacity => !self.template.layers.is_empty(),
            ComponentEditOperation::OverrideText => self
                .template
                .layers
                .iter()
                .any(|layer| matches!(&layer.content, ComponentLayerContent::Text(_))),
            ComponentEditOperation::OverrideColor => self.template.layers.iter().any(|layer| {
                matches!(
                    &layer.content,
                    ComponentLayerContent::Text(_)
                        | ComponentLayerContent::Rect(_)
                        | ComponentLayerContent::IsoStack(_)
                )
            }),
            ComponentEditOperation::OverrideWidth | ComponentEditOperation::OverrideHeight => {
                self.template.layers.iter().any(|layer| {
                    matches!(
                        &layer.content,
                        ComponentLayerContent::Rect(_)
                            | ComponentLayerContent::Image(_)
                            | ComponentLayerContent::IsoStack(_)
                    )
                })
            }
            ComponentEditOperation::OverrideCornerRadius => self
                .template
                .layers
                .iter()
                .any(|layer| matches!(&layer.content, ComponentLayerContent::Rect(_))),
            ComponentEditOperation::OverrideAsset => self
                .template
                .layers
                .iter()
                .any(|layer| matches!(&layer.content, ComponentLayerContent::Image(_))),
        }
    }

    fn validate_styles_and_intents(&self) -> CoreResult<()> {
        let static_subobjects = self
            .template
            .layers
            .iter()
            .map(|layer| layer.subobject_id.as_str())
            .collect::<BTreeSet<_>>();
        let iso_stacks = self
            .template
            .layers
            .iter()
            .filter(|layer| matches!(layer.content, ComponentLayerContent::IsoStack(_)))
            .map(|layer| layer.subobject_id.as_str())
            .collect::<BTreeSet<_>>();
        let slots = self
            .slots
            .iter()
            .map(|slot| (slot.name.as_str(), slot))
            .collect::<BTreeMap<_, _>>();
        let mut style_ids = BTreeSet::new();
        for style in &self.styles {
            validate_pack_identifier(
                &style.style_id,
                "invalid_component_style",
                "component style ids must be bounded ASCII identifiers",
            )?;
            if !style_ids.insert(style.style_id.as_str()) {
                return Err(validation_error(
                    format!(
                        "component {} declares duplicate style {:?}",
                        self.component_id, style.style_id
                    ),
                    "duplicate_component_style",
                ));
            }
            if style.overrides.is_empty() {
                return Err(validation_error(
                    format!(
                        "component {} style {:?} must declare at least one override",
                        self.component_id, style.style_id
                    ),
                    "empty_component_style",
                ));
            }
            for (subobject_id, style_override) in &style.overrides {
                validate_pack_identifier(
                    subobject_id,
                    "invalid_component_style_subobject",
                    "component style subobjects must be bounded ASCII identifiers",
                )?;
                if !static_subobjects.contains(subobject_id.as_str()) {
                    return Err(validation_error(
                        format!(
                            "component {} style {:?} targets non-static subobject {subobject_id:?}",
                            self.component_id, style.style_id
                        ),
                        "component_style_target_not_static_layer",
                    ));
                }
                if style_override.is_empty() {
                    return Err(validation_error(
                        format!(
                            "component {} style {:?} has an empty override for subobject {subobject_id:?}",
                            self.component_id, style.style_id
                        ),
                        "empty_component_style",
                    ));
                }
                if style_override
                    .opacity
                    .is_some_and(|opacity| !opacity.is_finite() || !(0.0..=1.0).contains(&opacity))
                {
                    return Err(validation_error(
                        format!(
                            "component {} style {:?} opacity must be finite and in 0..=1",
                            self.component_id, style.style_id
                        ),
                        "invalid_component_style_opacity",
                    ));
                }
                let layer = self
                    .template
                    .layers
                    .iter()
                    .find(|layer| layer.subobject_id == *subobject_id)
                    .ok_or_else(|| {
                        validation_error(
                            format!(
                                "component {} style {:?} targets unknown static subobject {subobject_id:?}",
                                self.component_id, style.style_id
                            ),
                            "component_style_target_not_static_layer",
                        )
                    })?;
                if style_override.color.is_some()
                    && !matches!(
                        &layer.content,
                        ComponentLayerContent::Text(_)
                            | ComponentLayerContent::Rect(_)
                            | ComponentLayerContent::IsoStack(_)
                    )
                {
                    return Err(validation_error(
                        format!(
                            "component {} style {:?} color is unsupported for subobject {subobject_id:?}",
                            self.component_id, style.style_id
                        ),
                        "component_style_property_unsupported",
                    ));
                }
            }
        }
        let mut intent_ids = BTreeSet::new();
        for intent in &self.animation_intents {
            validate_pack_identifier(
                &intent.intent_id,
                "invalid_animation_intent",
                "component animation intent ids must be bounded ASCII identifiers",
            )?;
            if !intent_ids.insert(intent.intent_id.as_str()) {
                return Err(validation_error(
                    format!(
                        "component {} declares duplicate animation intent {:?}",
                        self.component_id, intent.intent_id
                    ),
                    "duplicate_animation_intent",
                ));
            }
            validate_animation_templates(
                &intent.animations,
                &static_subobjects,
                None,
                &iso_stacks,
                &slots,
            )?;
        }
        Ok(())
    }

    fn validate_illustration(&self) -> CoreResult<()> {
        let requires_2_5d = self.required_features.contains(FEATURE_2_5D);
        let uses_iso_stack = self
            .template
            .layers
            .iter()
            .any(|layer| matches!(layer.content, ComponentLayerContent::IsoStack(_)));
        if uses_iso_stack && self.illustration.is_none() {
            return Err(validation_error(
                format!(
                    "component {} uses an isometric stack but declares no 2.5D illustration marker",
                    self.component_id
                ),
                "isometric_stack_illustration_required",
            ));
        }
        match (self.illustration, requires_2_5d) {
            (Some(IllustrationKind::Isometric2p5d), false) => {
                return Err(validation_error(
                    format!(
                        "component {} declares isometric 2.5D illustration but does not require feature {FEATURE_2_5D:?}",
                        self.component_id
                    ),
                    "illustration_feature_required",
                ));
            }
            (None, true) => {
                return Err(validation_error(
                    format!(
                        "component {} requires feature {FEATURE_2_5D:?} but declares no illustration marker",
                        self.component_id
                    ),
                    "illustration_marker_required",
                ));
            }
            _ => {}
        }
        Ok(())
    }

    pub fn style_definition(&self, style_id: &str) -> Option<&ComponentStyleDefinition> {
        self.styles.iter().find(|style| style.style_id == style_id)
    }

    pub fn animation_intent_definition(
        &self,
        intent_id: &str,
    ) -> Option<&ComponentAnimationIntentDefinition> {
        self.animation_intents
            .iter()
            .find(|intent| intent.intent_id == intent_id)
    }

    pub fn effective_animations(
        &self,
        animation_intent: Option<&str>,
    ) -> Option<&[ComponentAnimationTemplate]> {
        match animation_intent {
            Some(intent_id) => self
                .animation_intent_definition(intent_id)
                .map(|intent| intent.animations.as_slice()),
            None => Some(self.template.animations.as_slice()),
        }
    }

    /// Editability declared by a validated manifest. An unvalidated manifest
    /// without a declaration is treated as granting no operations.
    pub fn effective_editability(&self) -> ComponentEditability {
        self.editability
            .clone()
            .unwrap_or_else(|| ComponentEditability {
                levels: BTreeSet::from([EditabilityLevel::E2]),
                operations: BTreeSet::new(),
            })
    }

    fn validate_manual_overrides(
        &self,
        overrides: &BTreeMap<String, ComponentManualOverride>,
        animations: &[ComponentAnimationTemplate],
    ) -> CoreResult<()> {
        let editability = self.effective_editability();
        for (subobject_id, manual) in overrides {
            self.validate_manual_override(subobject_id, manual, &editability, animations)?;
        }
        Ok(())
    }

    fn validate_style_override(
        &self,
        style: &ComponentStyleDefinition,
        animations: &[ComponentAnimationTemplate],
    ) -> CoreResult<()> {
        for (subobject_id, style_override) in &style.overrides {
            for property in style_override.properties() {
                if property == ComponentOverrideProperty::Opacity
                    && override_conflicts_with_animation(animations, subobject_id, property)
                {
                    return Err(validation_error(
                        format!(
                            "component {} style {:?} opacity conflicts with an animation of subobject {subobject_id:?}",
                            self.component_id, style.style_id
                        ),
                        "component_style_animated_property",
                    ));
                }
            }
        }
        Ok(())
    }

    fn validate_manual_override(
        &self,
        subobject_id: &str,
        manual: &ComponentManualOverride,
        editability: &ComponentEditability,
        animations: &[ComponentAnimationTemplate],
    ) -> CoreResult<()> {
        manual.validate()?;
        let Some(layer) = self
            .template
            .layers
            .iter()
            .find(|layer| layer.subobject_id == subobject_id)
        else {
            return Err(validation_error(
                format!(
                    "component {} manual override targets non-static subobject {subobject_id:?}",
                    self.component_id
                ),
                "component_override_target_not_static_layer",
            ));
        };
        for property in manual.properties() {
            let operation = property.edit_operation();
            if !editability.has_operation(operation) {
                return Err(validation_error(
                    format!(
                        "component {} did not declare manual override operation for property {:?}",
                        self.component_id, property
                    ),
                    "component_override_not_declared",
                ));
            }
            if !layer_supports_override(&layer.content, property) {
                return Err(validation_error(
                    format!(
                        "component {} subobject {subobject_id:?} does not support override property {:?}",
                        self.component_id, property
                    ),
                    "component_override_property_unsupported",
                ));
            }
            if override_conflicts_with_animation(animations, subobject_id, property) {
                return Err(validation_error(
                    format!(
                        "component {} subobject {subobject_id:?} property {:?} is animated and cannot be manually overridden",
                        self.component_id, property
                    ),
                    "component_override_animated_property",
                ));
            }
            if matches!(
                property,
                ComponentOverrideProperty::Width | ComponentOverrideProperty::Height
            ) && matches!(&layer.content, ComponentLayerContent::Image(_))
            {
                let value = if property == ComponentOverrideProperty::Width {
                    manual.width
                } else {
                    manual.height
                };
                if value.is_some_and(|value| value <= 0.0) {
                    return Err(validation_error(
                        format!(
                            "component {} image override geometry must be positive",
                            self.component_id
                        ),
                        "invalid_component_override_geometry",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Whether a static template layer supports the requested override property.
    pub fn manual_override_support(
        &self,
        subobject_id: &str,
        property: ComponentOverrideProperty,
    ) -> Option<bool> {
        self.template
            .layers
            .iter()
            .find(|layer| layer.subobject_id == subobject_id)
            .map(|layer| layer_supports_override(&layer.content, property))
    }

    pub fn override_animated(
        &self,
        animation_intent: Option<&str>,
        subobject_id: &str,
        property: ComponentOverrideProperty,
    ) -> bool {
        self.effective_animations(animation_intent)
            .is_some_and(|animations| {
                override_conflicts_with_animation(animations, subobject_id, property)
            })
    }

    /// Whether the template binds one overridden property to a named slot.
    pub fn override_uses_slot(
        &self,
        subobject_id: &str,
        property: ComponentOverrideProperty,
        slot_name: &str,
    ) -> bool {
        let Some(layer) = self
            .template
            .layers
            .iter()
            .find(|layer| layer.subobject_id == subobject_id)
        else {
            return false;
        };
        match property {
            ComponentOverrideProperty::Transform => {
                number_uses_slot(&layer.transform.x, slot_name)
                    || number_uses_slot(&layer.transform.y, slot_name)
                    || number_uses_slot(&layer.transform.scale_x, slot_name)
                    || number_uses_slot(&layer.transform.scale_y, slot_name)
                    || number_uses_slot(&layer.transform.rotation_deg, slot_name)
            }
            ComponentOverrideProperty::Opacity => number_uses_slot(&layer.opacity, slot_name),
            ComponentOverrideProperty::Text => match &layer.content {
                ComponentLayerContent::Text(text) => text_binding_uses_slot(&text.text, slot_name),
                _ => false,
            },
            ComponentOverrideProperty::Color | ComponentOverrideProperty::CornerRadius => false,
            ComponentOverrideProperty::Width => match &layer.content {
                ComponentLayerContent::Rect(rect) => number_uses_slot(&rect.width, slot_name),
                ComponentLayerContent::Image(image) => number_uses_slot(&image.width, slot_name),
                ComponentLayerContent::IsoStack(stack) => {
                    number_uses_slot(&stack.plate_width, slot_name)
                }
                _ => false,
            },
            ComponentOverrideProperty::Height => match &layer.content {
                ComponentLayerContent::Rect(rect) => number_uses_slot(&rect.height, slot_name),
                ComponentLayerContent::Image(image) => number_uses_slot(&image.height, slot_name),
                ComponentLayerContent::IsoStack(stack) => {
                    number_uses_slot(&stack.plate_height, slot_name)
                }
                _ => false,
            },
            ComponentOverrideProperty::Asset => match &layer.content {
                ComponentLayerContent::Image(image) => {
                    asset_binding_uses_slot(&image.asset, slot_name)
                }
                _ => false,
            },
        }
    }

    fn validate_slot_values(
        &self,
        values: &BTreeMap<String, ComponentSlotValue>,
    ) -> CoreResult<()> {
        let slots = self
            .slots
            .iter()
            .map(|slot| (slot.name.as_str(), slot))
            .collect::<BTreeMap<_, _>>();
        for (name, value) in values {
            let slot = slots.get(name.as_str()).ok_or_else(|| {
                slot_error(
                    format!(
                        "component {} does not declare slot {:?}",
                        self.component_id, name
                    ),
                    "unknown_slot",
                    name,
                )
            })?;
            slot.validate_value(value)?;
        }
        for slot in &self.slots {
            if slot.required && slot.default.is_none() && !values.contains_key(slot.name.as_str()) {
                return Err(slot_error(
                    format!(
                        "required component slot {:?} has no value and no default",
                        slot.name
                    ),
                    "missing_required_slot",
                    &slot.name,
                ));
            }
        }
        Ok(())
    }
}

impl ComponentSlotDefinition {
    pub(crate) fn validate(&self) -> CoreResult<()> {
        let number_only = self.minimum.is_some() || self.maximum.is_some() || self.unit.is_some();
        if self.kind != ComponentSlotKind::Number && number_only {
            return Err(slot_error(
                format!(
                    "component slot {:?} uses numeric constraints but is not a number slot",
                    self.name
                ),
                "invalid_slot_schema",
                &self.name,
            ));
        }
        if self.kind != ComponentSlotKind::Text && self.max_text_bytes.is_some() {
            return Err(slot_error(
                format!(
                    "component slot {:?} declares max_text_bytes but is not a text slot",
                    self.name
                ),
                "invalid_slot_schema",
                &self.name,
            ));
        }
        if let Some(max_text_bytes) = self.max_text_bytes {
            if max_text_bytes == 0 || max_text_bytes as usize > MAX_COMPONENT_SLOT_TEXT_BYTES {
                return Err(slot_error(
                    format!(
                        "component slot {:?} max_text_bytes must be in 1..={}",
                        self.name, MAX_COMPONENT_SLOT_TEXT_BYTES
                    ),
                    "invalid_slot_schema",
                    &self.name,
                ));
            }
        }
        if self.kind == ComponentSlotKind::Number {
            if let Some(minimum) = self.minimum {
                if !minimum.is_finite() {
                    return Err(slot_error(
                        format!("component slot {:?} minimum must be finite", self.name),
                        "invalid_slot_schema",
                        &self.name,
                    ));
                }
            }
            if let Some(maximum) = self.maximum {
                if !maximum.is_finite() {
                    return Err(slot_error(
                        format!("component slot {:?} maximum must be finite", self.name),
                        "invalid_slot_schema",
                        &self.name,
                    ));
                }
            }
            if let (Some(minimum), Some(maximum)) = (self.minimum, self.maximum) {
                if minimum > maximum {
                    return Err(slot_error(
                        format!("component slot {:?} minimum exceeds maximum", self.name),
                        "invalid_slot_schema",
                        &self.name,
                    ));
                }
            }
            if let Some(unit) = &self.unit {
                if unit.trim().is_empty()
                    || unit.len() > MAX_COMPONENT_SLOT_NUMBER_UNIT_BYTES
                    || contains_control(unit)
                {
                    return Err(slot_error(
                        format!(
                            "component slot {:?} unit must be a non-empty bounded string",
                            self.name
                        ),
                        "invalid_slot_schema",
                        &self.name,
                    ));
                }
            }
        }
        if let Some(default) = &self.default {
            self.validate_value(default)?;
        }
        Ok(())
    }

    fn validate_value(&self, value: &ComponentSlotValue) -> CoreResult<()> {
        value.validate()?;
        let matches = matches!(
            (&self.kind, value),
            (ComponentSlotKind::Text, ComponentSlotValue::Text { .. })
                | (ComponentSlotKind::Number, ComponentSlotValue::Number { .. })
                | (
                    ComponentSlotKind::Boolean,
                    ComponentSlotValue::Boolean { .. }
                )
                | (ComponentSlotKind::Asset, ComponentSlotValue::Asset { .. })
        );
        if !matches {
            return Err(slot_error(
                format!("component slot {:?} expects {:?}", self.name, self.kind),
                "slot_type_mismatch",
                &self.name,
            ));
        }
        if let ComponentSlotValue::Text { text } = value {
            let maximum = self
                .max_text_bytes
                .map(|limit| limit as usize)
                .unwrap_or(MAX_COMPONENT_SLOT_TEXT_BYTES);
            if text.len() > maximum {
                return Err(slot_error(
                    format!(
                        "component slot {:?} text exceeds {} bytes",
                        self.name, maximum
                    ),
                    "slot_text_too_long",
                    &self.name,
                ));
            }
        }
        if let ComponentSlotValue::Number { value: number } = value {
            if self.minimum.is_some_and(|minimum| *number < minimum)
                || self.maximum.is_some_and(|maximum| *number > maximum)
            {
                return Err(slot_error(
                    format!(
                        "component slot {:?} number is outside its declared range",
                        self.name
                    ),
                    "slot_number_out_of_range",
                    &self.name,
                ));
            }
        }
        Ok(())
    }
}

impl RegisteredComponentPack {
    pub fn new(
        manifest: ComponentPackManifest,
        review_ref: impl Into<String>,
        registered_at_ms: i64,
    ) -> CoreResult<Self> {
        manifest.validate()?;
        let record = Self {
            content_hash: manifest.content_hash()?,
            manifest,
            review_ref: review_ref.into(),
            registered_at_ms,
            lifecycle_state: crate::pack_lifecycle::CapabilityPackLifecycleState::Enabled,
            lifecycle_updated_at_ms: registered_at_ms,
        };
        record.validate()?;
        Ok(record)
    }

    pub fn validate(&self) -> CoreResult<()> {
        self.manifest.validate()?;
        if self.content_hash != self.manifest.content_hash()? {
            return Err(validation_error(
                "registered component pack content hash does not match its manifest",
                "pack_hash_mismatch",
            ));
        }
        if self.review_ref.trim().is_empty()
            || self.review_ref.len() > MAX_COMPONENT_PACK_REVIEW_REF_BYTES
            || contains_control(&self.review_ref)
        {
            return Err(validation_error(
                "component pack review reference must be a non-empty bounded string",
                "invalid_review_ref",
            ));
        }
        if self.registered_at_ms <= 0 {
            return Err(validation_error(
                "component pack registration time must be positive",
                "invalid_registration_time",
            ));
        }
        if self.lifecycle_updated_at_ms != 0 && self.lifecycle_updated_at_ms < self.registered_at_ms
        {
            return Err(validation_error(
                "component pack lifecycle time must not precede its registration",
                "invalid_lifecycle_time",
            ));
        }
        Ok(())
    }
}

/// Builds a structurally valid component-instance value for one manifest.
///
/// This is a pure IR builder. It does not write a Revision, authorize use or
/// prove that the manifest was registered; callers performing a production
/// write must validate against the trusted Content registration first.
pub fn build_component_instance(
    manifest: &ComponentPackManifest,
    scene_id: SceneId,
    instance_id: ComponentInstanceId,
    component_id: &str,
    slot_values: BTreeMap<String, ComponentSlotValue>,
    data_ref: Option<AssetRef>,
) -> CoreResult<ComponentInstance> {
    manifest.validate()?;
    let component = manifest.component(component_id).ok_or_else(|| {
        pack_error(
            ErrorCode::NotFound,
            format!(
                "component {} is not declared by pack {}@{}",
                component_id, manifest.pack_id, manifest.version
            ),
            "unknown_component",
        )
    })?;
    let instance = ComponentInstance {
        instance_id,
        scene_id,
        component_id: component_id.to_owned(),
        pack_id: manifest.pack_id.clone(),
        pack_version: manifest.version.clone(),
        pack_hash: manifest.canonical_hash()?,
        stable_subobject_ids: component.stable_subobjects.clone(),
        slot_values,
        data_ref,
        style_override: None,
        animation_intent: None,
        manual_override: BTreeMap::new(),
    };
    manifest.validate_instance_validated(&instance)?;
    Ok(instance)
}

fn validate_pack_identifier(value: &str, reason: &str, message: &str) -> CoreResult<()> {
    validate_identifier(value)
        .map_err(|_| validation_error(message, reason))
        .map(|_| ())
}

fn layer_supports_override(
    content: &ComponentLayerContent,
    property: ComponentOverrideProperty,
) -> bool {
    match property {
        ComponentOverrideProperty::Transform | ComponentOverrideProperty::Opacity => true,
        ComponentOverrideProperty::Text => matches!(content, ComponentLayerContent::Text(_)),
        ComponentOverrideProperty::Color => matches!(
            content,
            ComponentLayerContent::Text(_)
                | ComponentLayerContent::Rect(_)
                | ComponentLayerContent::IsoStack(_)
        ),
        ComponentOverrideProperty::Width | ComponentOverrideProperty::Height => matches!(
            content,
            ComponentLayerContent::Rect(_)
                | ComponentLayerContent::Image(_)
                | ComponentLayerContent::IsoStack(_)
        ),
        ComponentOverrideProperty::CornerRadius => {
            matches!(content, ComponentLayerContent::Rect(_))
        }
        ComponentOverrideProperty::Asset => matches!(content, ComponentLayerContent::Image(_)),
    }
}

fn override_conflicts_with_animation(
    animations: &[ComponentAnimationTemplate],
    subobject_id: &str,
    property: ComponentOverrideProperty,
) -> bool {
    animations.iter().any(|animation| {
        animation.target_subobject == subobject_id
            && match property {
                ComponentOverrideProperty::Transform => matches!(
                    animation.property,
                    crate::composition::AnimationProperty::X
                        | crate::composition::AnimationProperty::Y
                        | crate::composition::AnimationProperty::ScaleX
                        | crate::composition::AnimationProperty::ScaleY
                        | crate::composition::AnimationProperty::RotationDeg
                ),
                ComponentOverrideProperty::Opacity => {
                    matches!(
                        animation.property,
                        crate::composition::AnimationProperty::Opacity
                    )
                }
                _ => false,
            }
    })
}

fn number_uses_slot(binding: &TemplateNumber, slot_name: &str) -> bool {
    matches!(binding, TemplateNumber::Slot { name } if name == slot_name)
}

fn text_binding_uses_slot(binding: &TemplateText, slot_name: &str) -> bool {
    matches!(binding, TemplateText::Slot { name } if name == slot_name)
}

fn asset_binding_uses_slot(binding: &TemplateAsset, slot_name: &str) -> bool {
    matches!(binding, TemplateAsset::Slot { name } if name == slot_name)
}

fn contains_control(value: &str) -> bool {
    value.chars().any(char::is_control)
}

fn slot_error(message: String, reason: &str, slot: &str) -> CoreError {
    validation_error(message, reason).with_details(serde_json::json!({
        "reason": reason,
        "slot": slot,
    }))
}

fn validation_error(message: impl Into<String>, reason: &str) -> CoreError {
    pack_error(ErrorCode::ValidationFailed, message, reason)
}

fn pack_error(code: ErrorCode, message: impl Into<String>, reason: &str) -> CoreError {
    CoreError::new(code, message)
        .with_stage("component.pack")
        .with_details(serde_json::json!({ "reason": reason }))
}
