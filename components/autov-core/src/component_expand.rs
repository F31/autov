//! Deterministic component-template expansion for pure compilation.
//!
//! Expansion derives native 2D layers and animations from a fixed Revision,
//! a fixed component instance, its pinned reviewed pack and the already
//! resolved dataset snapshots, including schema-permitted manual subobject
//! overrides. It never reads storage, resolves latest versions or executes pack
//! code. The derived composition keeps no component instances, so the existing
//! 2D renderer keeps its fail-closed guard for unexpanded RenderSpecs.

use autov_contracts::canonical::sha256_hex;
use autov_contracts::component::{
    ComponentInstance, ComponentManualOverride, ComponentOverrideProperty, ComponentSlotValue,
};
use autov_contracts::component_pack::{
    ComponentDefinition, ComponentPackManifest, ComponentStyleOverride,
};
use autov_contracts::component_template::{
    ComponentDatasetBarChartTemplate, ComponentDatasetTemplate, ComponentDatasetTextListTemplate,
    ComponentDatasetTextStyle, ComponentImageTemplate, ComponentIsoStackTemplate,
    ComponentLayerContent, ComponentLayerTemplate, ComponentRectTemplate, ComponentTextTemplate,
    TemplateAsset, TemplateNumber, TemplateText, ISO_STACK_ROTATION_DEG, ISO_STACK_SCALE_Y,
    MAX_ISO_STACK_PLATES,
};
use autov_contracts::composition::{
    Animation, AnimationProperty, Composition, ImageLayer, Keyframe, Layer, LayerContent,
    RectLayer, TextLayer, Transform,
};
use autov_contracts::content::{
    AssetRef, ContentHash, DatasetColumnSpec, DatasetSnapshot, DatasetValueKind,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{AnimationId, ComponentInstanceId, LayerId};
use std::collections::{BTreeMap, BTreeSet};

/// Derived composition plus the pinned pack hashes consumed by expansion.
#[derive(Debug, Clone, PartialEq)]
pub struct ExpandedComposition {
    pub composition: Composition,
    pub pack_hashes: BTreeMap<String, ContentHash>,
    pub dataset_hashes: BTreeMap<String, ContentHash>,
}

/// Expands every component instance into native scene layers and animations.
///
/// The source composition is never modified. If any instance cannot be
/// resolved against the supplied reviewed manifests, expansion fails as a
/// whole and the caller must not produce a render plan.
pub fn expand_composition(
    composition: &Composition,
    packs: &[ComponentPackManifest],
    datasets: &BTreeMap<ContentHash, DatasetSnapshot>,
) -> CoreResult<ExpandedComposition> {
    if composition.components.is_empty() {
        return Ok(ExpandedComposition {
            composition: composition.clone(),
            pack_hashes: BTreeMap::new(),
            dataset_hashes: BTreeMap::new(),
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
    let mut used_dataset_hashes = BTreeMap::new();
    let mut illustration = composition.illustration;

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
        if let Some(kind) = component.illustration {
            illustration = Some(kind);
        }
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
        let dataset_input = match (&instance.data_ref, component.template.dataset.as_ref()) {
            (None, None) => None,
            (None, Some(_)) => {
                return Err(expand_error(
                    ErrorCode::MissingInput,
                    format!(
                        "component instance {} template binds a dataset but the instance has no data_ref",
                        instance.instance_id
                    ),
                    "component_dataset_missing",
                ));
            }
            (Some(_), None) => {
                return Err(expand_error(
                    ErrorCode::ValidationFailed,
                    format!(
                        "component instance {} binds a dataset but its template declares no dataset binding",
                        instance.instance_id
                    ),
                    "component_dataset_template_missing",
                ));
            }
            (Some(data_ref), Some(template)) => {
                let snapshot = datasets.get(&data_ref.content_hash).ok_or_else(|| {
                    expand_error(
                        ErrorCode::MissingInput,
                        format!(
                            "component instance {} dataset snapshot {} is not resolved",
                            instance.instance_id,
                            data_ref.content_hash.as_str()
                        ),
                        "component_dataset_snapshot_missing",
                    )
                })?;
                snapshot.validate().map_err(|error| {
                    CoreError::new(
                        error.code,
                        format!(
                            "component instance {} dataset snapshot is invalid: {}",
                            instance.instance_id, error.message
                        ),
                    )
                    .with_stage("component.expand")
                    .with_details(error.details.unwrap_or_else(
                        || serde_json::json!({ "reason": "dataset_snapshot_invalid" }),
                    ))
                })?;
                Some((template, snapshot, data_ref))
            }
        };

        let resolver = SlotResolver {
            instance,
            component,
        };
        let style = match &instance.style_override {
            Some(style_id) => Some(component.style_definition(style_id).ok_or_else(|| {
                expand_error(
                    ErrorCode::ValidationFailed,
                    format!(
                        "component instance {} selects unknown style {style_id:?}",
                        instance.instance_id
                    ),
                    "component_style_override_unknown",
                )
            })?),
            None => None,
        };
        let effective_animations = component
            .effective_animations(instance.animation_intent.as_deref())
            .ok_or_else(|| {
                expand_error(
                    ErrorCode::ValidationFailed,
                    format!(
                        "component instance {} selects unknown animation intent {:?}",
                        instance.instance_id, instance.animation_intent
                    ),
                    "component_animation_intent_unknown",
                )
            })?;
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
            if let ComponentLayerContent::IsoStack(stack) = &template_layer.content {
                let style_override =
                    style.and_then(|style| style.overrides.get(&template_layer.subobject_id));
                let manual = instance.manual_override.get(&template_layer.subobject_id);
                new_layers.extend(resolve_iso_stack_layers(
                    &resolver,
                    instance,
                    template_layer,
                    stack,
                    style_override,
                    manual,
                    &mut existing_layer_ids,
                )?);
                continue;
            }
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
            let mut layer = Layer {
                id: layer_id,
                parent,
                transform,
                opacity: resolver.number(&template_layer.opacity, "opacity")?,
                content: resolve_content(&resolver, &template_layer.content)?,

                clip_rect: None,

                overlay_role: None,

                overlay_target: None,
            };
            if let Some(style) = style {
                if let Some(style_override) = style.overrides.get(&template_layer.subobject_id) {
                    layer = apply_style_override(layer, style_override, instance)?;
                }
            }
            if let Some(manual) = instance.manual_override.get(&template_layer.subobject_id) {
                layer = apply_manual_override(layer, manual, instance)?;
            }
            new_layers.push(layer);
        }
        if let Some((template, snapshot, data_ref)) = &dataset_input {
            new_layers.extend(resolve_dataset_layers(
                instance,
                template,
                snapshot,
                &mut existing_layer_ids,
            )?);
            used_dataset_hashes.insert(
                format!(
                    "component-dataset:{}@{}",
                    data_ref.asset_id.as_str(),
                    data_ref.content_hash.as_str()
                ),
                data_ref.content_hash.clone(),
            );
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
        let mut new_animations = Vec::with_capacity(effective_animations.len());
        for animation_template in effective_animations {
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
    expanded.illustration = illustration;
    Ok(ExpandedComposition {
        composition: expanded,
        pack_hashes: used_pack_hashes,
        dataset_hashes: used_dataset_hashes,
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
        ComponentLayerContent::IsoStack(_) => Err(expand_error(
            ErrorCode::Internal,
            "isometric stack must expand into native plate layers".to_owned(),
            "isometric_stack_expansion_unsupported",
        )),
    }
}

fn resolve_iso_stack_layers(
    resolver: &SlotResolver<'_>,
    instance: &ComponentInstance,
    template_layer: &ComponentLayerTemplate,
    stack: &ComponentIsoStackTemplate,
    style: Option<&ComponentStyleOverride>,
    manual: Option<&ComponentManualOverride>,
    existing_layer_ids: &mut BTreeSet<LayerId>,
) -> CoreResult<Vec<Layer>> {
    let plate_count = resolver.number(&stack.plate_count, "iso_stack.plate_count")?;
    if !plate_count.is_finite()
        || plate_count.fract() != 0.0
        || !(1.0..=MAX_ISO_STACK_PLATES as f32).contains(&plate_count)
    {
        return Err(expand_error(
            ErrorCode::ValidationFailed,
            format!(
                "isometric stack plate_count must be an integer from 1 to {MAX_ISO_STACK_PLATES}"
            ),
            "invalid_isometric_stack",
        ));
    }
    let plate_count = plate_count as u32;
    let mut plate_width = resolver.number(&stack.plate_width, "iso_stack.plate_width")?;
    let mut plate_height = resolver.number(&stack.plate_height, "iso_stack.plate_height")?;
    let plate_gap = resolver.number(&stack.plate_gap, "iso_stack.plate_gap")?;
    if plate_width <= 0.0 || plate_height <= 0.0 || plate_gap < 0.0 {
        return Err(expand_error(
            ErrorCode::ValidationFailed,
            "isometric stack plate dimensions must be positive and the gap non-negative".to_owned(),
            "invalid_isometric_stack",
        ));
    }
    let mut color = stack.color;
    let mut opacity = resolver.number(&template_layer.opacity, "opacity")?;
    let mut base = Transform {
        x: resolver.number(&template_layer.transform.x, "transform.x")?,
        y: resolver.number(&template_layer.transform.y, "transform.y")?,
        scale_x: resolver.number(&template_layer.transform.scale_x, "transform.scale_x")?,
        scale_y: resolver.number(&template_layer.transform.scale_y, "transform.scale_y")?,
        rotation_deg: resolver.number(
            &template_layer.transform.rotation_deg,
            "transform.rotation_deg",
        )?,
    };
    if let Some(style) = style {
        if let Some(value) = style.opacity {
            opacity = value;
        }
        if let Some(value) = style.color {
            color = value;
        }
    }
    if let Some(manual) = manual {
        if let Some(value) = manual.transform {
            base = value;
        }
        if let Some(value) = manual.opacity {
            opacity = value;
        }
        if let Some(value) = manual.color {
            color = value;
        }
        if let Some(value) = manual.width {
            plate_width = value;
        }
        if let Some(value) = manual.height {
            plate_height = value;
        }
    }
    let mut layers = Vec::with_capacity(plate_count as usize);
    for index in 0..plate_count {
        let plate_id = expanded_iso_stack_layer_id(
            &instance.instance_id,
            &template_layer.subobject_id,
            index,
        )?;
        if !existing_layer_ids.insert(plate_id.clone()) {
            return Err(expand_error(
                ErrorCode::ValidationFailed,
                format!(
                    "expanded isometric stack layer {plate_id} collides with an existing layer"
                ),
                "layer_id_collision",
            ));
        }
        layers.push(Layer {
            id: plate_id,
            parent: None,
            transform: Transform {
                x: base.x,
                y: base.y - (index as f32) * plate_gap,
                scale_x: base.scale_x,
                scale_y: base.scale_y * ISO_STACK_SCALE_Y,
                rotation_deg: base.rotation_deg + ISO_STACK_ROTATION_DEG,
            },
            opacity,
            content: LayerContent::Rect(RectLayer {
                width: plate_width,
                height: plate_height,
                color,
                corner_radius: 0.0,
            }),
            clip_rect: None,

            overlay_role: None,

            overlay_target: None,
        });
    }
    Ok(layers)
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

fn resolve_dataset_layers(
    instance: &ComponentInstance,
    template: &ComponentDatasetTemplate,
    snapshot: &DatasetSnapshot,
    existing_layer_ids: &mut BTreeSet<LayerId>,
) -> CoreResult<Vec<Layer>> {
    match template {
        ComponentDatasetTemplate::BarChart(chart) => {
            resolve_bar_chart_layers(instance, chart, snapshot, existing_layer_ids)
        }
        ComponentDatasetTemplate::TextList(list) => {
            resolve_text_list_layers(instance, list, snapshot, existing_layer_ids)
        }
    }
}

fn apply_style_override(
    mut layer: Layer,
    style: &ComponentStyleOverride,
    instance: &ComponentInstance,
) -> CoreResult<Layer> {
    if let Some(opacity) = style.opacity {
        layer.opacity = opacity;
    }
    if let Some(color) = style.color {
        match &mut layer.content {
            LayerContent::Text(spec) => spec.color = color,
            LayerContent::Rect(spec) => spec.color = color,
            LayerContent::Image(_) => {
                return Err(override_property_error(
                    instance,
                    &layer.id,
                    ComponentOverrideProperty::Color,
                ))
            }
        }
    }
    Ok(layer)
}

fn apply_manual_override(
    mut layer: Layer,
    manual: &ComponentManualOverride,
    instance: &ComponentInstance,
) -> CoreResult<Layer> {
    if let Some(transform) = manual.transform {
        layer.transform = transform;
    }
    if let Some(opacity) = manual.opacity {
        layer.opacity = opacity;
    }
    if let Some(text) = &manual.text {
        match &mut layer.content {
            LayerContent::Text(spec) => spec.text = text.clone(),
            _ => {
                return Err(override_property_error(
                    instance,
                    &layer.id,
                    ComponentOverrideProperty::Text,
                ))
            }
        }
    }
    if let Some(color) = manual.color {
        match &mut layer.content {
            LayerContent::Text(spec) => spec.color = color,
            LayerContent::Rect(spec) => spec.color = color,
            LayerContent::Image(_) => {
                return Err(override_property_error(
                    instance,
                    &layer.id,
                    ComponentOverrideProperty::Color,
                ))
            }
        }
    }
    if let Some(width) = manual.width {
        match &mut layer.content {
            LayerContent::Rect(spec) => spec.width = width,
            LayerContent::Image(spec) => spec.width = width,
            LayerContent::Text(_) => {
                return Err(override_property_error(
                    instance,
                    &layer.id,
                    ComponentOverrideProperty::Width,
                ))
            }
        }
    }
    if let Some(height) = manual.height {
        match &mut layer.content {
            LayerContent::Rect(spec) => spec.height = height,
            LayerContent::Image(spec) => spec.height = height,
            LayerContent::Text(_) => {
                return Err(override_property_error(
                    instance,
                    &layer.id,
                    ComponentOverrideProperty::Height,
                ))
            }
        }
    }
    if let Some(radius) = manual.corner_radius {
        match &mut layer.content {
            LayerContent::Rect(spec) => spec.corner_radius = radius,
            LayerContent::Text(_) | LayerContent::Image(_) => {
                return Err(override_property_error(
                    instance,
                    &layer.id,
                    ComponentOverrideProperty::CornerRadius,
                ))
            }
        }
    }
    if let Some(asset) = &manual.asset {
        match &mut layer.content {
            LayerContent::Image(spec) => spec.asset = asset.clone(),
            LayerContent::Text(_) | LayerContent::Rect(_) => {
                return Err(override_property_error(
                    instance,
                    &layer.id,
                    ComponentOverrideProperty::Asset,
                ))
            }
        }
    }
    Ok(layer)
}

fn override_property_error(
    instance: &ComponentInstance,
    layer_id: &LayerId,
    property: ComponentOverrideProperty,
) -> CoreError {
    expand_error(
        ErrorCode::ValidationFailed,
        format!(
            "component instance {} layer {} does not support manual override property {:?}",
            instance.instance_id, layer_id, property
        ),
        "component_override_property_unsupported",
    )
}

fn resolve_bar_chart_layers(
    instance: &ComponentInstance,
    chart: &ComponentDatasetBarChartTemplate,
    snapshot: &DatasetSnapshot,
    existing_layer_ids: &mut BTreeSet<LayerId>,
) -> CoreResult<Vec<Layer>> {
    if snapshot.report.key != chart.key_column {
        return Err(dataset_key_mismatch(
            &chart.key_column,
            &snapshot.report.key,
        ));
    }
    require_dataset_column(snapshot, &chart.key_column, DatasetValueKind::String)?;
    let value_column =
        require_dataset_column(snapshot, &chart.value_column, DatasetValueKind::Number)?;
    if value_column.unit.as_deref() != chart.unit.as_deref() {
        return Err(dataset_unit_mismatch(
            &chart.value_column,
            chart.unit.as_deref(),
            value_column.unit.as_deref(),
        ));
    }
    if let Some(label) = &chart.label {
        require_dataset_column(snapshot, &label.column, DatasetValueKind::String)?;
    }
    let row_count = u64::try_from(snapshot.rows.len()).unwrap_or(u64::MAX);
    if row_count > u64::from(chart.max_rows) {
        return Err(dataset_row_limit(row_count, u64::from(chart.max_rows)));
    }

    let mut rows = Vec::with_capacity(snapshot.rows.len());
    for (index, row) in snapshot.rows.iter().enumerate() {
        let row_number = u64::try_from(index + 1).unwrap_or(u64::MAX);
        let key = dataset_row_key(row, row_number, &chart.key_column)?;
        let value = dataset_row_number(row, row_number, &chart.value_column)?;
        if value < 0.0 {
            return Err(dataset_value_error(
                row_number,
                &chart.value_column,
                "dataset_value_out_of_range",
                "bar charts require non-negative values on the explicit zero baseline",
            ));
        }
        let label = match &chart.label {
            Some(label) => {
                let text = dataset_row_text(row, row_number, &label.column)?;
                if text.len() > label.style.max_text_bytes as usize {
                    return Err(dataset_text_too_long(
                        row_number,
                        &label.column,
                        label.style.max_text_bytes,
                    ));
                }
                Some(text)
            }
            None => None,
        };
        rows.push((key, value, label));
    }
    let max_value = rows
        .iter()
        .map(|(_, value, _)| *value)
        .fold(0.0_f64, f64::max);
    let step = f64::from(chart.bar_width) + f64::from(chart.bar_gap);
    let mut layers = Vec::new();
    for (index, (key, value, _)) in rows.iter().enumerate() {
        let height = if max_value > 0.0 {
            f64::from(chart.max_height) * (*value / max_value)
        } else {
            0.0
        };
        let x = f64::from(chart.origin_x) + index as f64 * step;
        let y = f64::from(chart.baseline_y) - height;
        let layer_id =
            expanded_dataset_layer_id(&instance.instance_id, &chart.bar_subobject_id, key)?;
        if !existing_layer_ids.insert(layer_id.clone()) {
            return Err(dataset_layer_collision(&layer_id));
        }
        layers.push(Layer {
            id: layer_id,
            parent: None,
            transform: dataset_transform(x, y)?,
            opacity: 1.0,
            content: LayerContent::Rect(RectLayer {
                width: chart.bar_width,
                height: finite_f32(height, "dataset bar height")?,
                color: chart.bar_color,
                corner_radius: 0.0,
            }),

            clip_rect: None,

            overlay_role: None,

            overlay_target: None,
        });
    }
    if let Some(label) = &chart.label {
        for (index, (key, _, label_text)) in rows.iter().enumerate() {
            let text = label_text.as_deref().ok_or_else(|| {
                internal_expand_error("dataset label row is missing its resolved text")
            })?;
            let x = f64::from(chart.origin_x) + index as f64 * step + f64::from(label.offset_x);
            let y = f64::from(chart.baseline_y) + f64::from(label.offset_y);
            let layer_id =
                expanded_dataset_layer_id(&instance.instance_id, &label.subobject_id, key)?;
            if !existing_layer_ids.insert(layer_id.clone()) {
                return Err(dataset_layer_collision(&layer_id));
            }
            layers.push(Layer {
                id: layer_id,
                parent: None,
                transform: dataset_transform(x, y)?,
                opacity: 1.0,
                content: resolve_dataset_text(text, &label.style),

                clip_rect: None,

                overlay_role: None,

                overlay_target: None,
            });
        }
    }
    Ok(layers)
}

fn resolve_text_list_layers(
    instance: &ComponentInstance,
    list: &ComponentDatasetTextListTemplate,
    snapshot: &DatasetSnapshot,
    existing_layer_ids: &mut BTreeSet<LayerId>,
) -> CoreResult<Vec<Layer>> {
    if snapshot.report.key != list.key_column {
        return Err(dataset_key_mismatch(&list.key_column, &snapshot.report.key));
    }
    require_dataset_column(snapshot, &list.key_column, DatasetValueKind::String)?;
    require_dataset_column(snapshot, &list.text_column, DatasetValueKind::String)?;
    let row_count = u64::try_from(snapshot.rows.len()).unwrap_or(u64::MAX);
    if row_count > u64::from(list.max_rows) {
        return Err(dataset_row_limit(row_count, u64::from(list.max_rows)));
    }
    let mut layers = Vec::with_capacity(snapshot.rows.len());
    for (index, row) in snapshot.rows.iter().enumerate() {
        let row_number = u64::try_from(index + 1).unwrap_or(u64::MAX);
        let key = dataset_row_key(row, row_number, &list.key_column)?;
        let text = dataset_row_text(row, row_number, &list.text_column)?;
        if text.len() > list.style.max_text_bytes as usize {
            return Err(dataset_text_too_long(
                row_number,
                &list.text_column,
                list.style.max_text_bytes,
            ));
        }
        let x = f64::from(list.origin_x);
        let y = f64::from(list.origin_y) + index as f64 * f64::from(list.row_height);
        let layer_id =
            expanded_dataset_layer_id(&instance.instance_id, &list.text_subobject_id, key)?;
        if !existing_layer_ids.insert(layer_id.clone()) {
            return Err(dataset_layer_collision(&layer_id));
        }
        layers.push(Layer {
            id: layer_id,
            parent: None,
            transform: dataset_transform(x, y)?,
            opacity: 1.0,
            content: resolve_dataset_text(text, &list.style),

            clip_rect: None,

            overlay_role: None,

            overlay_target: None,
        });
    }
    Ok(layers)
}

fn require_dataset_column<'a>(
    snapshot: &'a DatasetSnapshot,
    name: &str,
    kind: DatasetValueKind,
) -> CoreResult<&'a DatasetColumnSpec> {
    let column = snapshot
        .report
        .columns
        .iter()
        .find(|column| column.name == name)
        .ok_or_else(|| {
            expand_error(
                ErrorCode::ValidationFailed,
                format!("dataset template references undeclared column {name:?}"),
                "dataset_column_missing",
            )
        })?;
    if column.kind != kind {
        return Err(expand_error(
            ErrorCode::ValidationFailed,
            format!("dataset column {name:?} must have kind {kind:?} for this component template"),
            "dataset_column_type_mismatch",
        ));
    }
    Ok(column)
}

fn dataset_row_key<'a>(
    row: &'a serde_json::Value,
    row_number: u64,
    column: &str,
) -> CoreResult<&'a str> {
    row.get(column)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| {
            dataset_value_error(
                row_number,
                column,
                "dataset_missing_value",
                "row is missing a string stable key",
            )
        })
}

fn dataset_row_number(row: &serde_json::Value, row_number: u64, column: &str) -> CoreResult<f64> {
    row.get(column)
        .and_then(serde_json::Value::as_f64)
        .filter(|value| value.is_finite())
        .ok_or_else(|| {
            dataset_value_error(
                row_number,
                column,
                "dataset_missing_value",
                "row is missing a finite numeric value",
            )
        })
}

fn dataset_row_text<'a>(
    row: &'a serde_json::Value,
    row_number: u64,
    column: &str,
) -> CoreResult<&'a str> {
    row.get(column)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| {
            dataset_value_error(
                row_number,
                column,
                "dataset_missing_value",
                "row is missing a string value",
            )
        })
}

fn resolve_dataset_text(text: &str, style: &ComponentDatasetTextStyle) -> LayerContent {
    LayerContent::Text(TextLayer {
        text: text.to_owned(),
        font_family: style.font_family.clone(),
        font_fallbacks: style.font_fallbacks.clone(),
        font_size: style.font_size,
        color: style.color,
        max_width: style.max_width,
        line_height: style.line_height,
    })
}

fn dataset_transform(x: f64, y: f64) -> CoreResult<Transform> {
    Ok(Transform {
        x: finite_f32(x, "dataset layer x")?,
        y: finite_f32(y, "dataset layer y")?,
        scale_x: 1.0,
        scale_y: 1.0,
        rotation_deg: 0.0,
    })
}

fn expanded_dataset_layer_id(
    instance_id: &ComponentInstanceId,
    subobject_id: &str,
    row_key: &str,
) -> CoreResult<LayerId> {
    let digest =
        sha256_hex(format!("{}\0{}\0{}", instance_id.as_str(), subobject_id, row_key).as_bytes());
    LayerId::new(format!("component-row-{}", &digest[..32]))
}

fn dataset_key_mismatch(expected: &str, actual: &str) -> CoreError {
    expand_error(
        ErrorCode::ValidationFailed,
        format!(
            "dataset snapshot stable key {:?} does not match component binding key {:?}",
            actual, expected
        ),
        "dataset_key_mismatch",
    )
}

fn dataset_unit_mismatch(column: &str, expected: Option<&str>, actual: Option<&str>) -> CoreError {
    expand_error(
        ErrorCode::ValidationFailed,
        format!(
            "dataset column {:?} unit {:?} does not match component binding unit {:?}",
            column, actual, expected
        ),
        "dataset_unit_mismatch",
    )
}

fn dataset_row_limit(rows: u64, maximum: u64) -> CoreError {
    expand_error(
        ErrorCode::ValidationFailed,
        format!(
            "dataset snapshot has {rows} rows but the component binding allows at most {maximum}"
        ),
        "dataset_row_limit",
    )
}

fn dataset_text_too_long(row: u64, column: &str, maximum: u32) -> CoreError {
    CoreError::new(
        ErrorCode::ValidationFailed,
        format!(
            "dataset row {row} column {column:?} exceeds the {maximum} byte component text limit"
        ),
    )
    .with_stage("component.expand")
    .with_details(serde_json::json!({
        "reason": "dataset_text_too_long",
        "row": row,
        "column": column,
        "maximum": maximum,
    }))
}

fn dataset_value_error(row: u64, column: &str, reason: &str, message: &str) -> CoreError {
    CoreError::new(
        ErrorCode::ValidationFailed,
        format!("dataset row {row} column {column:?}: {message}"),
    )
    .with_stage("component.expand")
    .with_details(serde_json::json!({
        "reason": reason,
        "row": row,
        "column": column,
    }))
}

fn dataset_layer_collision(layer_id: &LayerId) -> CoreError {
    expand_error(
        ErrorCode::ValidationFailed,
        format!("expanded dataset component layer {layer_id} collides with an existing layer"),
        "layer_id_collision",
    )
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

fn expanded_iso_stack_layer_id(
    instance_id: &ComponentInstanceId,
    subobject_id: &str,
    plate_index: u32,
) -> CoreResult<LayerId> {
    let digest = sha256_hex(
        format!(
            "{}\0{}\0iso-stack\0{}",
            instance_id.as_str(),
            subobject_id,
            plate_index
        )
        .as_bytes(),
    );
    LayerId::new(format!("component-iso-{}", &digest[..32]))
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
