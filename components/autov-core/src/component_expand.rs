//! Deterministic component-template expansion for pure compilation.
//!
//! Expansion derives native 2D layers and animations from a fixed Revision,
//! a fixed component instance and its pinned reviewed pack. It never reads
//! storage, resolves latest versions or executes pack code. The derived
//! composition keeps no component instances, so the existing 2D renderer keeps
//! its fail-closed guard for unexpanded RenderSpecs.

use autov_contracts::canonical::sha256_hex;
use autov_contracts::component::{ComponentInstance, ComponentSlotValue};
use autov_contracts::component_pack::{ComponentDefinition, ComponentPackManifest};
use autov_contracts::component_template::{
    ComponentImageTemplate, ComponentLayerContent, ComponentRectTemplate, ComponentTextTemplate,
    TemplateAsset, TemplateNumber, TemplateText,
};
use autov_contracts::composition::{
    Animation, AnimationProperty, Composition, ImageLayer, Keyframe, Layer, LayerContent,
    RectLayer, TextLayer, Transform,
};
use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{AnimationId, ComponentInstanceId, LayerId};
use std::collections::{BTreeMap, BTreeSet};

/// Derived composition plus the pinned pack hashes consumed by expansion.
#[derive(Debug, Clone, PartialEq)]
pub struct ExpandedComposition {
    pub composition: Composition,
    pub pack_hashes: BTreeMap<String, ContentHash>,
}

/// Expands every component instance into native scene layers and animations.
///
/// The source composition is never modified. If any instance cannot be
/// resolved against the supplied reviewed manifests, expansion fails as a
/// whole and the caller must not produce a render plan.
pub fn expand_composition(
    composition: &Composition,
    packs: &[ComponentPackManifest],
) -> CoreResult<ExpandedComposition> {
    if composition.components.is_empty() {
        return Ok(ExpandedComposition {
            composition: composition.clone(),
            pack_hashes: BTreeMap::new(),
        });
    }

    let mut pack_lookup = BTreeMap::new();
    let mut pack_hashes = BTreeMap::new();
    for pack in packs {
        pack.validate()?;
        let key = (pack.pack_id.clone(), pack.version.clone());
        let hash = pack.content_hash()?;
        if let Some(existing) = pack_hashes.get(&key) {
            if existing != &hash {
                return Err(expand_error(
                    ErrorCode::ValidationFailed,
                    format!(
                        "component pack {}@{} was supplied with conflicting manifests",
                        pack.pack_id, pack.version
                    ),
                    "component_pack_conflict",
                ));
            }
            continue;
        }
        pack_hashes.insert(key.clone(), hash);
        pack_lookup.insert(key, pack);
    }

    let mut expanded = composition.clone();
    expanded.components.clear();
    let mut scene_indices = BTreeMap::new();
    for (index, scene) in expanded.scenes.iter().enumerate() {
        scene_indices.insert(scene.id.clone(), index);
    }
    let mut existing_layer_ids = expanded
        .scenes
        .iter()
        .flat_map(|scene| scene.layers.iter().map(|layer| layer.id.clone()))
        .collect::<BTreeSet<_>>();
    let mut existing_animation_ids = expanded
        .scenes
        .iter()
        .map(|scene| {
            scene
                .animations
                .iter()
                .map(|animation| animation.id.clone())
                .collect::<BTreeSet<_>>()
        })
        .collect::<Vec<_>>();
    let mut used_pack_hashes = BTreeMap::new();

    for instance in &composition.components {
        let key = (instance.pack_id.clone(), instance.pack_version.clone());
        let manifest = *pack_lookup.get(&key).ok_or_else(|| {
            CoreError::new(
                ErrorCode::MissingInput,
                format!(
                    "component pack {}@{} is not registered",
                    instance.pack_id, instance.pack_version
                ),
            )
            .with_stage("component.expand")
            .with_details(serde_json::json!({
                "reason": "component_pack_not_registered",
                "pack_id": instance.pack_id.as_str(),
                "version": instance.pack_version,
            }))
        })?;
        manifest.validate_instance(instance)?;
        if instance.data_ref.is_some() {
            return Err(expand_error(
                ErrorCode::UnsupportedOperation,
                format!(
                    "component instance {} binds a dataset, but dataset-driven expansion is not implemented",
                    instance.instance_id
                ),
                "component_data_binding_unavailable",
            ));
        }
        let component = manifest.component(&instance.component_id).ok_or_else(|| {
            expand_error(
                ErrorCode::NotFound,
                format!(
                    "component {} is not declared by pack {}@{}",
                    instance.component_id, manifest.pack_id, manifest.version
                ),
                "unknown_component",
            )
        })?;
        if component.template.is_empty() {
            return Err(expand_error(
                ErrorCode::UnsupportedOperation,
                format!(
                    "component {} in pack {}@{} has no expansion template",
                    instance.component_id, manifest.pack_id, manifest.version
                ),
                "component_template_missing",
            ));
        }

        let resolver = SlotResolver {
            instance,
            component,
        };
        let layer_ids_by_subobject = component
            .template
            .layers
            .iter()
            .map(|template_layer| {
                let layer_id =
                    expanded_layer_id(&instance.instance_id, &template_layer.subobject_id)?;
                Ok((template_layer.subobject_id.as_str(), layer_id))
            })
            .collect::<CoreResult<BTreeMap<_, _>>>()?;
        let mut new_layers = Vec::with_capacity(component.template.layers.len());
        for template_layer in &component.template.layers {
            let layer_id = layer_ids_by_subobject
                .get(template_layer.subobject_id.as_str())
                .cloned()
                .ok_or_else(|| {
                    internal_expand_error("expanded layer is missing its subobject id")
                })?;
            if !existing_layer_ids.insert(layer_id.clone()) {
                return Err(expand_error(
                    ErrorCode::ValidationFailed,
                    format!(
                        "expanded component layer {} collides with an existing layer",
                        layer_id
                    ),
                    "layer_id_collision",
                ));
            }
            let parent = match &template_layer.parent {
                Some(parent) => Some(
                    layer_ids_by_subobject
                        .get(parent.as_str())
                        .cloned()
                        .ok_or_else(|| {
                            internal_expand_error("expanded parent subobject is missing")
                        })?,
                ),
                None => None,
            };
            let transform = Transform {
                x: resolver.number(&template_layer.transform.x, "transform.x")?,
                y: resolver.number(&template_layer.transform.y, "transform.y")?,
                scale_x: resolver.number(&template_layer.transform.scale_x, "transform.scale_x")?,
                scale_y: resolver.number(&template_layer.transform.scale_y, "transform.scale_y")?,
                rotation_deg: resolver.number(
                    &template_layer.transform.rotation_deg,
                    "transform.rotation_deg",
                )?,
            };
            new_layers.push(Layer {
                id: layer_id,
                parent,
                transform,
                opacity: resolver.number(&template_layer.opacity, "opacity")?,
                content: resolve_content(&resolver, &template_layer.content)?,
            });
        }

        let scene_index = *scene_indices.get(&instance.scene_id).ok_or_else(|| {
            expand_error(
                ErrorCode::NotFound,
                format!(
                    "component instance {} references unknown scene {}",
                    instance.instance_id, instance.scene_id
                ),
                "target_not_in_composition",
            )
        })?;
        let mut new_animations = Vec::with_capacity(component.template.animations.len());
        for animation_template in &component.template.animations {
            let target_id = layer_ids_by_subobject
                .get(animation_template.target_subobject.as_str())
                .cloned()
                .ok_or_else(|| internal_expand_error("animation target subobject is missing"))?;
            let animation_id = expanded_animation_id(
                &instance.instance_id,
                &animation_template.target_subobject,
                animation_template.property,
            )?;
            if !existing_animation_ids[scene_index].insert(animation_id.clone()) {
                return Err(expand_error(
                    ErrorCode::ValidationFailed,
                    format!(
                        "expanded component animation {} collides with an existing animation",
                        animation_id
                    ),
                    "animation_id_collision",
                ));
            }
            let mut keyframes = Vec::with_capacity(animation_template.keyframes.len());
            for keyframe in &animation_template.keyframes {
                keyframes.push(Keyframe {
                    time: keyframe.time,
                    value: resolver.number(&keyframe.value, "animation keyframe")?,
                });
            }
            new_animations.push(Animation {
                id: animation_id,
                target_id,
                property: animation_template.property,
                keyframes,
            });
        }

        let scene = &mut expanded.scenes[scene_index];
        scene.layers.extend(new_layers);
        scene.animations.extend(new_animations);
        let hash = pack_hashes.get(&key).cloned().ok_or_else(|| {
            internal_expand_error("expanded pack hash is missing after validation")
        })?;
        used_pack_hashes.insert(
            format!("component-pack:{}@{}", manifest.pack_id, manifest.version),
            hash,
        );
    }

    expanded.validate()?;
    Ok(ExpandedComposition {
        composition: expanded,
        pack_hashes: used_pack_hashes,
    })
}

struct SlotResolver<'a> {
    instance: &'a ComponentInstance,
    component: &'a ComponentDefinition,
}

impl SlotResolver<'_> {
    fn value(&self, name: &str) -> CoreResult<&ComponentSlotValue> {
        if let Some(value) = self.instance.slot_values.get(name) {
            return Ok(value);
        }
        if let Some(slot) = self.component.slots.iter().find(|slot| slot.name == name) {
            if let Some(default) = &slot.default {
                return Ok(default);
            }
        }
        Err(CoreError::new(
            ErrorCode::MissingInput,
            format!(
                "component instance {} has no value or default for slot {name:?}",
                self.instance.instance_id
            ),
        )
        .with_stage("component.expand")
        .with_details(serde_json::json!({
            "reason": "component_slot_missing",
            "slot": name,
        })))
    }

    fn text(&self, binding: &TemplateText) -> CoreResult<String> {
        match binding {
            TemplateText::Literal { value } => Ok(value.clone()),
            TemplateText::Slot { name } => match self.value(name)? {
                ComponentSlotValue::Text { text } => Ok(text.clone()),
                _ => Err(slot_type_error(self.instance, name, "text")),
            },
        }
    }

    fn number(&self, binding: &TemplateNumber, field: &str) -> CoreResult<f32> {
        let number = match binding {
            TemplateNumber::Literal { value } => *value,
            TemplateNumber::Slot { name } => match self.value(name)? {
                ComponentSlotValue::Number { value } => *value,
                _ => return Err(slot_type_error(self.instance, name, "number")),
            },
        };
        finite_f32(number, field)
    }

    fn asset(&self, binding: &TemplateAsset) -> CoreResult<AssetRef> {
        match binding {
            TemplateAsset::Literal { asset } => Ok(asset.clone()),
            TemplateAsset::Slot { name } => match self.value(name)? {
                ComponentSlotValue::Asset { asset } => Ok(asset.clone()),
                _ => Err(slot_type_error(self.instance, name, "asset")),
            },
        }
    }
}

fn resolve_content(
    resolver: &SlotResolver<'_>,
    content: &ComponentLayerContent,
) -> CoreResult<LayerContent> {
    match content {
        ComponentLayerContent::Text(template) => resolve_text(resolver, template),
        ComponentLayerContent::Rect(template) => resolve_rect(resolver, template),
        ComponentLayerContent::Image(template) => resolve_image(resolver, template),
    }
}

fn resolve_text(
    resolver: &SlotResolver<'_>,
    template: &ComponentTextTemplate,
) -> CoreResult<LayerContent> {
    Ok(LayerContent::Text(TextLayer {
        text: resolver.text(&template.text)?,
        font_family: template.font_family.clone(),
        font_fallbacks: template.font_fallbacks.clone(),
        font_size: resolver.number(&template.font_size, "text.font_size")?,
        color: template.color,
        max_width: template.max_width,
        line_height: template.line_height,
    }))
}

fn resolve_rect(
    resolver: &SlotResolver<'_>,
    template: &ComponentRectTemplate,
) -> CoreResult<LayerContent> {
    Ok(LayerContent::Rect(RectLayer {
        width: resolver.number(&template.width, "rect.width")?,
        height: resolver.number(&template.height, "rect.height")?,
        color: template.color,
        corner_radius: template.corner_radius,
    }))
}

fn resolve_image(
    resolver: &SlotResolver<'_>,
    template: &ComponentImageTemplate,
) -> CoreResult<LayerContent> {
    Ok(LayerContent::Image(ImageLayer {
        asset: resolver.asset(&template.asset)?,
        width: resolver.number(&template.width, "image.width")?,
        height: resolver.number(&template.height, "image.height")?,
    }))
}

fn finite_f32(value: f64, field: &str) -> CoreResult<f32> {
    if !value.is_finite() || !(value as f32).is_finite() {
        return Err(expand_error(
            ErrorCode::ValidationFailed,
            format!("component template {field} value is not a finite f32"),
            "component_value_out_of_range",
        ));
    }
    Ok(value as f32)
}

fn expanded_layer_id(instance_id: &ComponentInstanceId, subobject_id: &str) -> CoreResult<LayerId> {
    let digest = sha256_hex(format!("{}\0{}", instance_id.as_str(), subobject_id).as_bytes());
    LayerId::new(format!("component-{}", &digest[..32]))
}

fn expanded_animation_id(
    instance_id: &ComponentInstanceId,
    subobject_id: &str,
    property: AnimationProperty,
) -> CoreResult<AnimationId> {
    let digest = sha256_hex(
        format!(
            "{}\0{}\0{}",
            instance_id.as_str(),
            subobject_id,
            property.as_str()
        )
        .as_bytes(),
    );
    AnimationId::new(format!("component-anim-{}", &digest[..32]))
}

fn slot_type_error(instance: &ComponentInstance, slot: &str, expected: &str) -> CoreError {
    CoreError::new(
        ErrorCode::ValidationFailed,
        format!(
            "component instance {} slot {slot:?} is not a {expected} value",
            instance.instance_id
        ),
    )
    .with_stage("component.expand")
    .with_details(serde_json::json!({
        "reason": "slot_type_mismatch",
        "slot": slot,
    }))
}

fn internal_expand_error(message: &str) -> CoreError {
    CoreError::new(ErrorCode::Internal, message).with_stage("component.expand")
}

fn expand_error(code: ErrorCode, message: String, reason: &str) -> CoreError {
    CoreError::new(code, message)
        .with_stage("component.expand")
        .with_details(serde_json::json!({ "reason": reason }))
}
