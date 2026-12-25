use crate::component_detach;
use autov_contracts::component::ComponentOverrideProperty;
use autov_contracts::component_pack::ComponentPackManifest;
use autov_contracts::composition::{
    Canvas, Composition, Layer, LayerContent, LockedProperty, ManualLock, PlacementMode,
    SequenceConstraint, TrackItemSource,
};
use autov_contracts::content::{ContentHash, DatasetSnapshot};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{ComponentInstanceId, LayerId, SceneId};
use autov_contracts::project::{ChangedObject, CompositionCommand};
use autov_contracts::time::{PlaybackSpeed, TimeInterval};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct AppliedComposition {
    pub composition: Composition,
    pub changed_objects: Vec<ChangedObject>,
}

/// Applies a command batch to a clone of the base composition. Any error
/// discards the clone: callers persist only the returned complete snapshot.
pub fn apply_composition_commands(
    base: &Composition,
    commands: &[CompositionCommand],
) -> CoreResult<AppliedComposition> {
    apply_composition_commands_with_context(base, commands, &[], &BTreeMap::new())
}

/// Applies a command batch with already resolved component pack manifests and
/// dataset snapshots. Only detach needs this context; other commands keep the
/// same pure behavior as `apply_composition_commands`.
pub fn apply_composition_commands_with_context(
    base: &Composition,
    commands: &[CompositionCommand],
    packs: &[ComponentPackManifest],
    datasets: &BTreeMap<ContentHash, DatasetSnapshot>,
) -> CoreResult<AppliedComposition> {
    let mut composition = base.clone();
    composition.validate()?;
    let mut changed = Vec::new();
    for command in commands {
        apply_one(&mut composition, command, &mut changed, packs, datasets)?;
    }
    composition.validate()?;
    Ok(AppliedComposition {
        composition,
        changed_objects: changed,
    })
}

fn apply_one(
    composition: &mut Composition,
    command: &CompositionCommand,
    changed: &mut Vec<ChangedObject>,
    packs: &[ComponentPackManifest],
    datasets: &BTreeMap<ContentHash, DatasetSnapshot>,
) -> CoreResult<()> {
    match command {
        CompositionCommand::SetCanvas {
            width,
            height,
            background,
        } => {
            composition.canvas = Canvas::new(*width, *height, *background)?;
            changed.push(changed_object("canvas", "canvas"));
        }
        CompositionCommand::AddScene { scene_id, duration } => {
            if composition.scene(scene_id).is_some() {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!("scene {scene_id} already exists"),
                ));
            }
            let duration = autov_contracts::composition::DurationSpec::fixed(*duration)?;
            composition
                .scenes
                .push(autov_contracts::composition::Scene {
                    id: scene_id.clone(),
                    duration,
                    layers: Vec::new(),
                    animations: Vec::new(),
                });
            changed.push(changed_object("scene", scene_id));
        }
        CompositionCommand::RemoveScene { scene_id } => {
            if composition
                .components
                .iter()
                .any(|component| &component.scene_id == scene_id)
            {
                return Err(CoreError::validation(format!(
                    "scene {scene_id} is still referenced by a component instance"
                )));
            }
            if composition
                .manual_locks
                .iter()
                .any(|lock| &lock.scene_id == scene_id)
            {
                return Err(CoreError::validation(format!(
                    "scene {scene_id} has manual locks; unlock before removal"
                )));
            }
            if composition.tracks.iter().any(|track| {
                track.items.iter().any(|item| {
                    matches!(&item.source, TrackItemSource::Scene { scene_id: id } if id == scene_id)
                })
            }) {
                return Err(CoreError::validation(format!(
                    "scene {scene_id} is still referenced by a non-primary track item"
                )));
            }
            let index = composition
                .scenes
                .iter()
                .position(|scene| &scene.id == scene_id)
                .ok_or_else(|| CoreError::not_found(format!("scene {scene_id} not found")))?;
            composition.scenes.remove(index);
            match &mut composition.primary_scene_track.placement {
                PlacementMode::Sequential {
                    ordered_refs,
                    constraints,
                } => {
                    ordered_refs.retain(|id| id != scene_id);
                    constraints.retain(|constraint| match constraint {
                        SequenceConstraint::Gap { after_scene, .. }
                        | SequenceConstraint::Transition { after_scene, .. } => {
                            after_scene != scene_id
                        }
                    });
                }
                PlacementMode::Free {
                    explicit_placements,
                } => {
                    explicit_placements.retain(|placement| &placement.scene_id != scene_id);
                }
            }
            changed.push(changed_object("scene", scene_id));
        }
        CompositionCommand::SetSceneDuration { scene_id, duration } => {
            check_scene_lock(composition, scene_id, LockedProperty::Duration)?;
            let scene = composition
                .scenes
                .iter_mut()
                .find(|scene| &scene.id == scene_id)
                .ok_or_else(|| CoreError::not_found(format!("scene {scene_id} not found")))?;
            scene.duration = autov_contracts::composition::DurationSpec::fixed(*duration)?;
            changed.push(changed_object("scene_duration", scene_id));
        }
        CompositionCommand::AddLayer { scene_id, layer } => {
            if composition
                .scenes
                .iter()
                .flat_map(|scene| scene.layers.iter())
                .any(|existing| existing.id == layer.id)
            {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!("layer {} already exists", layer.id),
                ));
            }
            let scene = composition
                .scenes
                .iter_mut()
                .find(|scene| &scene.id == scene_id)
                .ok_or_else(|| CoreError::not_found(format!("scene {scene_id} not found")))?;
            scene.layers.push(layer.clone());
            changed.push(changed_object("layer", &layer.id));
        }
        CompositionCommand::RemoveLayer { scene_id, layer_id } => {
            if composition
                .manual_locks
                .iter()
                .any(|lock| &lock.scene_id == scene_id && lock.layer_id.as_ref() == Some(layer_id))
            {
                return Err(CoreError::validation(format!(
                    "layer {layer_id} has manual locks; unlock before removal"
                )));
            }
            let scene = composition
                .scenes
                .iter_mut()
                .find(|scene| &scene.id == scene_id)
                .ok_or_else(|| CoreError::not_found(format!("scene {scene_id} not found")))?;
            if scene
                .animations
                .iter()
                .any(|animation| &animation.target_id == layer_id)
            {
                return Err(CoreError::validation(format!(
                    "layer {layer_id} still has animations; remove animations first"
                )));
            }
            let index = scene
                .layers
                .iter()
                .position(|layer| &layer.id == layer_id)
                .ok_or_else(|| CoreError::not_found(format!("layer {layer_id} not found")))?;
            scene.layers.remove(index);
            changed.push(changed_object("layer", layer_id));
        }
        CompositionCommand::SetLayerText {
            scene_id,
            layer_id,
            text,
        } => {
            check_layer_lock(composition, scene_id, layer_id, LockedProperty::Text)?;
            let layer = find_layer_mut(composition, scene_id, layer_id)?;
            match &mut layer.content {
                LayerContent::Text(spec) => spec.text = text.clone(),
                _ => {
                    return Err(CoreError::validation(format!(
                        "layer {layer_id} is not a text layer"
                    )))
                }
            }
            changed.push(changed_object("text", layer_id));
        }
        CompositionCommand::SetLayerTransform {
            scene_id,
            layer_id,
            transform,
        } => {
            check_layer_lock(composition, scene_id, layer_id, LockedProperty::Transform)?;
            let layer = find_layer_mut(composition, scene_id, layer_id)?;
            layer.transform = *transform;
            changed.push(changed_object("transform", layer_id));
        }
        CompositionCommand::SetLayerOpacity {
            scene_id,
            layer_id,
            opacity,
        } => {
            check_layer_lock(composition, scene_id, layer_id, LockedProperty::Opacity)?;
            let layer = find_layer_mut(composition, scene_id, layer_id)?;
            layer.opacity = *opacity;
            changed.push(changed_object("opacity", layer_id));
        }
        CompositionCommand::SetLayerAsset {
            scene_id,
            layer_id,
            asset,
        } => {
            let layer = find_layer_mut(composition, scene_id, layer_id)?;
            match &mut layer.content {
                LayerContent::Image(image) => image.asset = asset.clone(),
                _ => {
                    return Err(CoreError::validation(format!(
                        "layer {layer_id} is not an image layer"
                    )))
                }
            }
            changed.push(changed_object("asset", layer_id));
        }
        CompositionCommand::SetLayerClipRect {
            scene_id,
            layer_id,
            clip_rect,
        } => {
            if let Some(clip_rect) = clip_rect {
                clip_rect.validate()?;
            }
            check_layer_lock(composition, scene_id, layer_id, LockedProperty::Geometry)?;
            let layer = find_layer_mut(composition, scene_id, layer_id)?;
            layer.clip_rect = *clip_rect;
            changed.push(changed_object("clip_rect", layer_id));
        }
        CompositionCommand::AddOverlay { scene_id, overlay } => {
            if overlay.overlay_role.is_none() {
                return Err(CoreError::validation(
                    "AddOverlay requires an explicit overlay_role",
                ));
            }
            let scene = composition
                .scenes
                .iter_mut()
                .find(|scene| &scene.id == scene_id)
                .ok_or_else(|| CoreError::not_found(format!("scene {scene_id} not found")))?;
            if scene.layers.iter().any(|layer| layer.id == overlay.id) {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!("layer {} already exists", overlay.id),
                ));
            }
            let overlay_id = overlay.id.clone();
            scene.layers.push(overlay.clone());
            changed.push(changed_object("overlay_layer", overlay_id));
        }
        CompositionCommand::SetLayerOverlayRole {
            scene_id,
            layer_id,
            overlay_role,
        } => {
            check_layer_lock(composition, scene_id, layer_id, LockedProperty::Geometry)?;
            let layer = find_layer_mut(composition, scene_id, layer_id)?;
            layer.overlay_role = *overlay_role;
            changed.push(changed_object("overlay_role", layer_id));
        }
        CompositionCommand::AddOverlayRect {
            scene_id,
            layer_id,
            role,
            transform,
            width,
            height,
            color,
            corner_radius,
        } => {
            if !matches!(
                role,
                autov_contracts::overlay::OverlayRole::Mask
                    | autov_contracts::overlay::OverlayRole::Highlight
            ) {
                return Err(CoreError::validation(
                    "AddOverlayRect supports only mask and highlight roles",
                ));
            }
            if !width.is_finite() || !height.is_finite() || *width <= 0.0 || *height <= 0.0 {
                return Err(CoreError::validation(
                    "overlay rectangle width and height must be positive and finite",
                ));
            }
            if !corner_radius.is_finite() || *corner_radius < 0.0 {
                return Err(CoreError::validation(
                    "overlay rectangle corner_radius must be non-negative and finite",
                ));
            }
            let scene = composition
                .scenes
                .iter_mut()
                .find(|scene| &scene.id == scene_id)
                .ok_or_else(|| CoreError::not_found(format!("scene {scene_id} not found")))?;
            if scene.layers.iter().any(|layer| &layer.id == layer_id) {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!("layer {layer_id} already exists"),
                ));
            }
            scene.layers.push(autov_contracts::composition::Layer {
                id: layer_id.clone(),
                parent: None,
                transform: *transform,
                opacity: 1.0,
                content: autov_contracts::composition::LayerContent::Rect(
                    autov_contracts::composition::RectLayer {
                        width: *width,
                        height: *height,
                        color: *color,
                        corner_radius: *corner_radius,
                    },
                ),
                clip_rect: None,
                overlay_role: Some(*role),

                overlay_target: None,
            });
            changed.push(changed_object("overlay_layer", layer_id));
        }
        CompositionCommand::AddOverlayMagnify {
            scene_id,
            source_layer_id,
            layer_id,
            scale,
            clip_rect,
        } => {
            if !scale.is_finite() || *scale <= 0.0 {
                return Err(CoreError::validation(
                    "overlay magnify scale must be positive and finite",
                ));
            }
            if let Some(clip_rect) = clip_rect {
                clip_rect.validate()?;
            }
            let scene = composition
                .scenes
                .iter_mut()
                .find(|scene| &scene.id == scene_id)
                .ok_or_else(|| CoreError::not_found(format!("scene {scene_id} not found")))?;
            let source = scene
                .layers
                .iter()
                .find(|layer| &layer.id == source_layer_id)
                .cloned()
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "magnify source layer {source_layer_id} not found"
                    ))
                })?;
            if source.parent.is_some() {
                return Err(CoreError::validation(
                    "magnify source layer must be top-level to preserve canvas coordinates",
                ));
            }
            if scene.layers.iter().any(|layer| &layer.id == layer_id) {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!("layer {layer_id} already exists"),
                ));
            }
            let mut transform = source.transform;
            transform.scale_x *= *scale;
            transform.scale_y *= *scale;
            let source_animations: Vec<_> = scene
                .animations
                .iter()
                .filter(|animation| &animation.target_id == source_layer_id)
                .cloned()
                .collect();
            scene.layers.push(autov_contracts::composition::Layer {
                id: layer_id.clone(),
                parent: None,
                transform,
                opacity: source.opacity,
                content: source.content,
                clip_rect: *clip_rect,
                overlay_role: Some(autov_contracts::overlay::OverlayRole::Magnify),

                overlay_target: None,
            });
            for (index, animation) in source_animations.into_iter().enumerate() {
                let animation_id = autov_contracts::ids::AnimationId::new(format!(
                    "{}-magnify-{}",
                    layer_id.as_str(),
                    index + 1
                ))?;
                if scene
                    .animations
                    .iter()
                    .any(|existing| existing.id == animation_id)
                {
                    return Err(CoreError::new(
                        ErrorCode::AlreadyExists,
                        format!("animation {animation_id} already exists"),
                    ));
                }
                let keyframes = animation
                    .keyframes
                    .iter()
                    .map(|keyframe| autov_contracts::composition::Keyframe {
                        time: keyframe.time,
                        value: if matches!(
                            animation.property,
                            autov_contracts::composition::AnimationProperty::ScaleX
                                | autov_contracts::composition::AnimationProperty::ScaleY
                        ) {
                            keyframe.value * *scale
                        } else {
                            keyframe.value
                        },
                    })
                    .collect();
                scene
                    .animations
                    .push(autov_contracts::composition::Animation {
                        id: animation_id.clone(),
                        target_id: layer_id.clone(),
                        property: animation.property,
                        keyframes,
                    });
                changed.push(changed_object("animation", animation_id));
            }
            changed.push(changed_object("overlay_layer", layer_id));
        }
        CompositionCommand::SetOverlayTarget {
            scene_id,
            layer_id,
            target,
        } => {
            check_layer_lock(composition, scene_id, layer_id, LockedProperty::Geometry)?;
            let layer = find_layer_mut(composition, scene_id, layer_id)?;
            layer.overlay_target = target.clone();
            changed.push(changed_object("overlay_target", layer_id));
        }
        CompositionCommand::AddAnimation {
            scene_id,
            animation,
        } => {
            let scene = composition
                .scenes
                .iter_mut()
                .find(|scene| &scene.id == scene_id)
                .ok_or_else(|| CoreError::not_found(format!("scene {scene_id} not found")))?;
            if scene
                .animations
                .iter()
                .any(|existing| existing.id == animation.id)
            {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!(
                        "animation {} already exists in scene {scene_id}",
                        animation.id
                    ),
                ));
            }
            if !scene
                .layers
                .iter()
                .any(|layer| layer.id == animation.target_id)
            {
                return Err(CoreError::validation(format!(
                    "animation {} targets unknown layer {}",
                    animation.id, animation.target_id
                )));
            }
            scene.animations.push(animation.clone());
            changed.push(changed_object("animation", &animation.id));
        }
        CompositionCommand::RemoveAnimation {
            scene_id,
            animation_id,
        } => {
            let scene = composition
                .scenes
                .iter_mut()
                .find(|scene| &scene.id == scene_id)
                .ok_or_else(|| CoreError::not_found(format!("scene {scene_id} not found")))?;
            let index = scene
                .animations
                .iter()
                .position(|animation| &animation.id == animation_id)
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "animation {animation_id} not found in scene {scene_id}"
                    ))
                })?;
            scene.animations.remove(index);
            changed.push(changed_object("animation", animation_id));
        }
        CompositionCommand::SetPrimaryPlacement { placement } => {
            if composition.primary_scene_track.locked {
                return Err(CoreError::validation(
                    "primary scene track is manually locked",
                ));
            }
            composition.primary_scene_track.placement = placement.clone();
            changed.push(changed_object("placement", "primary"));
        }
        CompositionCommand::SetTrackItemTiming {
            track_id,
            item_id,
            start,
            duration,
        } => {
            start.validate()?;
            duration.validate()?;
            if duration.ticks <= 0 {
                return Err(CoreError::validation(
                    "track item duration must be positive",
                ));
            }
            let track = composition
                .tracks
                .iter_mut()
                .find(|track| &track.id == track_id)
                .ok_or_else(|| CoreError::not_found(format!("track {track_id} not found")))?;
            if track.locked {
                return Err(CoreError::validation("track is manually locked"));
            }
            let item = track
                .items
                .iter_mut()
                .find(|item| &item.id == item_id)
                .ok_or_else(|| CoreError::not_found(format!("track item {item_id} not found")))?;
            item.start = *start;
            item.duration = *duration;
            changed.push(changed_object("track_item", item_id));
        }
        CompositionCommand::SetTrackItemSourceRange {
            track_id,
            item_id,
            source_range,
        } => {
            let validated_range = match source_range {
                Some(range) => Some(TimeInterval::new(range.start, range.end)?),
                None => None,
            };
            let track = composition
                .tracks
                .iter_mut()
                .find(|track| &track.id == track_id)
                .ok_or_else(|| CoreError::not_found(format!("track {track_id} not found")))?;
            if track.locked {
                return Err(CoreError::validation("track is manually locked"));
            }
            let item = track
                .items
                .iter_mut()
                .find(|item| &item.id == item_id)
                .ok_or_else(|| CoreError::not_found(format!("track item {item_id} not found")))?;
            item.source_range = validated_range;
            if let Some(range) = item.source_range {
                item.duration = item.speed.timeline_duration(range)?;
            } else if item.speed != PlaybackSpeed::default() {
                return Err(CoreError::validation(
                    "cannot clear source_range while track item speed is not 1x",
                ));
            }
            changed.push(changed_object("track_item", item_id));
        }
        CompositionCommand::SetTrackItemSpeed {
            track_id,
            item_id,
            speed,
        } => {
            speed.validate()?;
            let track = composition
                .tracks
                .iter_mut()
                .find(|track| &track.id == track_id)
                .ok_or_else(|| CoreError::not_found(format!("track {track_id} not found")))?;
            if track.locked {
                return Err(CoreError::validation("track is manually locked"));
            }
            let item = track
                .items
                .iter_mut()
                .find(|item| &item.id == item_id)
                .ok_or_else(|| CoreError::not_found(format!("track item {item_id} not found")))?;
            let Some(range) = item.source_range else {
                return Err(CoreError::validation(
                    "track item speed requires an explicit source_range",
                ));
            };
            item.speed = *speed;
            item.duration = speed.timeline_duration(range)?;
            changed.push(changed_object("track_item", item_id));
        }
        CompositionCommand::SetTrackFlags {
            track_id,
            muted,
            locked,
        } => {
            if &composition.primary_scene_track.id == track_id {
                composition.primary_scene_track.muted = *muted;
                composition.primary_scene_track.locked = *locked;
            } else {
                let track = composition
                    .tracks
                    .iter_mut()
                    .find(|track| &track.id == track_id)
                    .ok_or_else(|| CoreError::not_found(format!("track {track_id} not found")))?;
                track.muted = *muted;
                track.locked = *locked;
            }
            changed.push(changed_object("track", track_id));
        }
        CompositionCommand::AddTrack { track } => {
            if composition.primary_scene_track.id == track.id
                || composition
                    .tracks
                    .iter()
                    .any(|existing| existing.id == track.id)
            {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!("track {} already exists", track.id),
                ));
            }
            composition.tracks.push(track.clone());
            changed.push(changed_object("track", track.id.clone()));
        }
        CompositionCommand::RemoveTrack { track_id } => {
            let index = composition
                .tracks
                .iter()
                .position(|track| &track.id == track_id)
                .ok_or_else(|| CoreError::not_found(format!("track {track_id} not found")))?;
            if composition.tracks[index].locked {
                return Err(CoreError::validation("track is manually locked"));
            }
            composition.tracks.remove(index);
            changed.push(changed_object("track", track_id));
        }
        CompositionCommand::AddTrackItem { track_id, item } => {
            item.start.validate()?;
            item.duration.validate()?;
            if item.duration.ticks <= 0 {
                return Err(CoreError::validation(
                    "track item duration must be positive",
                ));
            }
            let track = composition
                .tracks
                .iter_mut()
                .find(|track| &track.id == track_id)
                .ok_or_else(|| CoreError::not_found(format!("track {track_id} not found")))?;
            if track.locked {
                return Err(CoreError::validation("track is manually locked"));
            }
            if track.items.iter().any(|existing| existing.id == item.id) {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!("track item {} already exists", item.id),
                ));
            }
            track.items.push(item.clone());
            changed.push(changed_object("track_item", item.id.clone()));
        }
        CompositionCommand::RemoveTrackItem { track_id, item_id } => {
            let track = composition
                .tracks
                .iter_mut()
                .find(|track| &track.id == track_id)
                .ok_or_else(|| CoreError::not_found(format!("track {track_id} not found")))?;
            if track.locked {
                return Err(CoreError::validation("track is manually locked"));
            }
            let index = track
                .items
                .iter()
                .position(|item| &item.id == item_id)
                .ok_or_else(|| CoreError::not_found(format!("track item {item_id} not found")))?;
            track.items.remove(index);
            changed.push(changed_object("track_item", item_id));
        }
        CompositionCommand::AddManualLock { lock } => {
            if composition.manual_locks.contains(lock) {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    "manual lock already exists",
                ));
            }
            composition.manual_locks.push(lock.clone());
            changed.push(changed_object("manual_lock", lock_key(lock)));
        }
        CompositionCommand::RemoveManualLock { lock } => {
            let index = composition
                .manual_locks
                .iter()
                .position(|existing| existing == lock)
                .ok_or_else(|| CoreError::not_found("manual lock not found"))?;
            composition.manual_locks.remove(index);
            changed.push(changed_object("manual_lock", lock_key(lock)));
        }
        CompositionCommand::SetCueBinding { binding } => {
            binding.validate()?;
            let scene = composition
                .scenes
                .iter()
                .find(|scene| scene.id == binding.scene_id)
                .ok_or_else(|| {
                    CoreError::validation(format!(
                        "cue binding {} references unknown scene {}",
                        binding.binding_id, binding.scene_id
                    ))
                })?;
            if !scene
                .animations
                .iter()
                .any(|animation| animation.id == binding.target_id)
            {
                return Err(CoreError::validation(format!(
                    "cue binding {} references unknown animation {}",
                    binding.binding_id, binding.target_id
                )));
            }
            if let Some(existing) = composition
                .cue_bindings
                .iter_mut()
                .find(|existing| existing.binding_id == binding.binding_id)
            {
                *existing = binding.clone();
            } else {
                composition.cue_bindings.push(binding.clone());
            }
            changed.push(changed_object("cue_binding", binding.binding_id.clone()));
        }
        CompositionCommand::RemoveCueBinding { binding_id } => {
            let index = composition
                .cue_bindings
                .iter()
                .position(|binding| &binding.binding_id == binding_id)
                .ok_or_else(|| {
                    CoreError::not_found(format!("cue binding {binding_id} not found"))
                })?;
            composition.cue_bindings.remove(index);
            changed.push(changed_object("cue_binding", binding_id));
        }
        CompositionCommand::InstantiateComponent { instance } => {
            instance.validate()?;
            if composition.component(&instance.instance_id).is_some() {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!("component instance {} already exists", instance.instance_id),
                ));
            }
            if composition.scene(&instance.scene_id).is_none() {
                return Err(CoreError::not_found(format!(
                    "scene {} not found",
                    instance.scene_id
                )));
            }
            composition.components.push(instance.clone());
            changed.push(changed_object("component", &instance.instance_id));
        }
        CompositionCommand::RemoveComponentInstance { instance_id } => {
            if composition
                .manual_locks
                .iter()
                .any(|lock| lock.component_instance_id.as_ref() == Some(instance_id))
            {
                return Err(CoreError::validation(
                    "component instance has manual locks; unlock before removal",
                ));
            }
            let index = composition
                .components
                .iter()
                .position(|component| &component.instance_id == instance_id)
                .ok_or_else(|| {
                    CoreError::not_found(format!("component instance {instance_id} not found"))
                })?;
            composition.components.remove(index);
            changed.push(changed_object("component", instance_id));
        }
        CompositionCommand::SetComponentSlot {
            instance_id,
            slot_name,
            value,
        } => {
            check_component_slot_lock(composition, instance_id, slot_name)?;
            let instance = composition
                .components
                .iter_mut()
                .find(|component| &component.instance_id == instance_id)
                .ok_or_else(|| {
                    CoreError::not_found(format!("component instance {instance_id} not found"))
                })?;
            instance
                .slot_values
                .insert(slot_name.clone(), value.clone());
            changed.push(changed_object(
                "component_slot",
                format!("{instance_id}:{slot_name}"),
            ));
        }
        CompositionCommand::SetComponentDataRef {
            instance_id,
            data_ref,
        } => {
            check_component_data_lock(composition, instance_id)?;
            let instance = composition
                .components
                .iter_mut()
                .find(|component| &component.instance_id == instance_id)
                .ok_or_else(|| {
                    CoreError::not_found(format!("component instance {instance_id} not found"))
                })?;
            instance.data_ref = data_ref.clone();
            changed.push(changed_object("component_data", instance_id));
        }
        CompositionCommand::DetachComponent {
            instance_id,
            preview_hash,
        } => {
            let applied = component_detach::detach_component_in_composition(
                composition,
                instance_id,
                preview_hash,
                packs,
                datasets,
            )?;
            changed.extend(applied.changed_objects);
        }
        CompositionCommand::SetComponentOverride {
            instance_id,
            subobject_id,
            property,
            value,
        } => {
            check_component_override_lock(composition, instance_id, subobject_id, *property)?;
            let instance = composition
                .components
                .iter_mut()
                .find(|component| &component.instance_id == instance_id)
                .ok_or_else(|| {
                    CoreError::not_found(format!("component instance {instance_id} not found"))
                })?;
            if !instance
                .stable_subobject_ids
                .iter()
                .any(|id| id == subobject_id)
            {
                return Err(CoreError::not_found(format!(
                    "component instance {instance_id} has no subobject {subobject_id:?}"
                )));
            }
            let manual = instance
                .manual_override
                .entry(subobject_id.clone())
                .or_default();
            manual.set(*property, value.clone())?;
            changed.push(changed_object(
                "component_override",
                format!("{instance_id}:{subobject_id}:{}", property.as_str()),
            ));
        }
        CompositionCommand::ClearComponentOverride {
            instance_id,
            subobject_id,
            property,
        } => {
            check_component_override_lock(composition, instance_id, subobject_id, *property)?;
            let instance = composition
                .components
                .iter_mut()
                .find(|component| &component.instance_id == instance_id)
                .ok_or_else(|| {
                    CoreError::not_found(format!("component instance {instance_id} not found"))
                })?;
            let remove;
            {
                let manual = instance
                    .manual_override
                    .get_mut(subobject_id)
                    .ok_or_else(|| {
                        CoreError::not_found(format!(
                            "component instance {instance_id} has no manual override for subobject {subobject_id:?}"
                        ))
                    })?;
                if !manual.clear(*property) {
                    return Err(CoreError::not_found(format!(
                        "component instance {instance_id} subobject {subobject_id:?} has no {:?} override",
                        property
                    )));
                }
                remove = manual.is_empty();
            }
            if remove {
                instance.manual_override.remove(subobject_id);
            }
            changed.push(changed_object(
                "component_override",
                format!("{instance_id}:{subobject_id}:{}", property.as_str()),
            ));
        }
        CompositionCommand::SetComponentStyleOverride {
            instance_id,
            style_id,
        } => {
            let instance = composition
                .components
                .iter_mut()
                .find(|component| &component.instance_id == instance_id)
                .ok_or_else(|| {
                    CoreError::not_found(format!("component instance {instance_id} not found"))
                })?;
            instance.style_override = Some(style_id.clone());
            changed.push(changed_object("component_style", instance_id));
        }
        CompositionCommand::ClearComponentStyleOverride { instance_id } => {
            let instance = composition
                .components
                .iter_mut()
                .find(|component| &component.instance_id == instance_id)
                .ok_or_else(|| {
                    CoreError::not_found(format!("component instance {instance_id} not found"))
                })?;
            if instance.style_override.take().is_none() {
                return Err(CoreError::not_found(format!(
                    "component instance {instance_id} has no style override"
                )));
            }
            changed.push(changed_object("component_style", instance_id));
        }
        CompositionCommand::SetComponentAnimationIntent {
            instance_id,
            intent_id,
        } => {
            let instance = composition
                .components
                .iter_mut()
                .find(|component| &component.instance_id == instance_id)
                .ok_or_else(|| {
                    CoreError::not_found(format!("component instance {instance_id} not found"))
                })?;
            instance.animation_intent = Some(intent_id.clone());
            changed.push(changed_object("component_animation_intent", instance_id));
        }
        CompositionCommand::ClearComponentAnimationIntent { instance_id } => {
            let instance = composition
                .components
                .iter_mut()
                .find(|component| &component.instance_id == instance_id)
                .ok_or_else(|| {
                    CoreError::not_found(format!("component instance {instance_id} not found"))
                })?;
            if instance.animation_intent.take().is_none() {
                return Err(CoreError::not_found(format!(
                    "component instance {instance_id} has no animation intent"
                )));
            }
            changed.push(changed_object("component_animation_intent", instance_id));
        }
    }
    Ok(())
}

fn check_component_slot_lock(
    composition: &Composition,
    instance_id: &ComponentInstanceId,
    slot_name: &str,
) -> CoreResult<()> {
    if composition.manual_locks.iter().any(|lock| {
        lock.component_instance_id.as_ref() == Some(instance_id)
            && lock.property == LockedProperty::ComponentSlot
            && lock.slot_name.as_deref() == Some(slot_name)
    }) {
        return Err(CoreError::validation(format!(
            "component instance {instance_id} slot {slot_name:?} is manually locked"
        ))
        .with_stage("composition.component")
        .with_details(serde_json::json!({
            "reason": "component_slot_locked",
            "instance_id": instance_id.as_str(),
            "slot": slot_name,
        })));
    }
    Ok(())
}

fn check_component_data_lock(
    composition: &Composition,
    instance_id: &ComponentInstanceId,
) -> CoreResult<()> {
    if composition.manual_locks.iter().any(|lock| {
        lock.component_instance_id.as_ref() == Some(instance_id)
            && lock.property == LockedProperty::ComponentData
    }) {
        return Err(CoreError::validation(format!(
            "component instance {instance_id} data binding is manually locked"
        ))
        .with_stage("composition.component")
        .with_details(serde_json::json!({
            "reason": "component_data_locked",
            "instance_id": instance_id.as_str(),
        })));
    }
    Ok(())
}

fn check_component_override_lock(
    composition: &Composition,
    instance_id: &ComponentInstanceId,
    subobject_id: &str,
    property: ComponentOverrideProperty,
) -> CoreResult<()> {
    if composition.manual_locks.iter().any(|lock| {
        lock.component_instance_id.as_ref() == Some(instance_id)
            && lock.property == LockedProperty::ComponentOverride
            && lock.subobject_id.as_deref() == Some(subobject_id)
            && lock.override_property == Some(property)
    }) {
        return Err(CoreError::validation(format!(
            "component instance {instance_id} subobject {subobject_id:?} override property {property:?} is manually locked"
        ))
        .with_stage("composition.component")
        .with_details(serde_json::json!({
            "reason": "component_override_locked",
            "instance_id": instance_id.as_str(),
            "subobject_id": subobject_id,
            "property": property.as_str(),
        })));
    }
    Ok(())
}

fn find_layer_mut<'a>(
    composition: &'a mut Composition,
    scene_id: &SceneId,
    layer_id: &LayerId,
) -> CoreResult<&'a mut Layer> {
    let scene = composition
        .scenes
        .iter_mut()
        .find(|scene| &scene.id == scene_id)
        .ok_or_else(|| CoreError::not_found(format!("scene {scene_id} not found")))?;
    scene
        .layers
        .iter_mut()
        .find(|layer| &layer.id == layer_id)
        .ok_or_else(|| CoreError::not_found(format!("layer {layer_id} not found")))
}

fn check_scene_lock(
    composition: &Composition,
    scene_id: &SceneId,
    property: LockedProperty,
) -> CoreResult<()> {
    if composition.manual_locks.iter().any(|lock| {
        &lock.scene_id == scene_id && lock.layer_id.is_none() && lock.property == property
    }) {
        return Err(CoreError::validation(format!(
            "scene {scene_id} property {property:?} is manually locked"
        )));
    }
    Ok(())
}

fn check_layer_lock(
    composition: &Composition,
    scene_id: &SceneId,
    layer_id: &LayerId,
    property: LockedProperty,
) -> CoreResult<()> {
    if composition.manual_locks.iter().any(|lock| {
        &lock.scene_id == scene_id
            && lock.layer_id.as_ref() == Some(layer_id)
            && lock.property == property
    }) {
        return Err(CoreError::validation(format!(
            "layer {layer_id} property {property:?} is manually locked"
        )));
    }
    Ok(())
}

fn changed_object(kind: impl Into<String>, id: impl ToString) -> ChangedObject {
    ChangedObject {
        kind: kind.into(),
        id: id.to_string(),
    }
}

fn lock_key(lock: &ManualLock) -> String {
    lock.identity_key()
}
