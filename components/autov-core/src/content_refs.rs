use autov_contracts::component::{ComponentInstance, ComponentOverrideValue, ComponentSlotValue};
use autov_contracts::composition::{Composition, Layer, LayerContent, TrackItemSource};
use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::ids::AssetId;
use autov_contracts::project::CompositionCommand;
use std::collections::BTreeMap;

/// Collects a deterministic, de-duplicated set of asset references reachable
/// from a Composition, including track items and component manual overrides.
pub fn composition_asset_refs(composition: &Composition) -> Vec<AssetRef> {
    let mut refs = BTreeMap::<(AssetId, ContentHash), AssetRef>::new();
    for scene in &composition.scenes {
        for layer in &scene.layers {
            collect_layer_asset_refs(layer, &mut refs);
        }
    }
    for track in &composition.tracks {
        for item in &track.items {
            if let TrackItemSource::Asset { asset } = &item.source {
                insert_asset_ref(asset, &mut refs);
            }
        }
    }
    for component in &composition.components {
        collect_component_asset_refs(component, &mut refs);
    }
    refs.into_values().collect()
}

/// Collects asset references that a typed proposal command may introduce.
pub fn command_asset_refs(commands: &[CompositionCommand]) -> Vec<AssetRef> {
    let mut refs = BTreeMap::<(AssetId, ContentHash), AssetRef>::new();
    for command in commands {
        match command {
            CompositionCommand::AddLayer { layer, .. } => {
                collect_layer_asset_refs(layer, &mut refs);
            }
            CompositionCommand::AddOverlay { overlay, .. } => {
                collect_layer_asset_refs(overlay, &mut refs);
            }
            CompositionCommand::AddTrack { track } => {
                for item in &track.items {
                    if let TrackItemSource::Asset { asset } = &item.source {
                        insert_asset_ref(asset, &mut refs);
                    }
                }
            }
            CompositionCommand::AddTrackItem { item, .. } => {
                if let TrackItemSource::Asset { asset } = &item.source {
                    insert_asset_ref(asset, &mut refs);
                }
            }
            CompositionCommand::SetLayerAsset { asset, .. } => {
                insert_asset_ref(asset, &mut refs);
            }
            CompositionCommand::SetOverlayTarget {
                target: Some(autov_contracts::overlay::OverlayTarget::Image { asset }),
                ..
            }
            | CompositionCommand::SetOverlayTarget {
                target: Some(autov_contracts::overlay::OverlayTarget::VideoFrame { asset, .. }),
                ..
            } => {
                insert_asset_ref(asset, &mut refs);
            }
            CompositionCommand::InstantiateComponent { instance } => {
                collect_component_asset_refs(instance, &mut refs);
            }
            CompositionCommand::SetComponentDataRef {
                data_ref: Some(asset),
                ..
            } => {
                insert_asset_ref(asset, &mut refs);
            }
            CompositionCommand::SetComponentSlot {
                value: ComponentSlotValue::Asset { asset },
                ..
            }
            | CompositionCommand::SetComponentOverride {
                value: ComponentOverrideValue::Asset { asset },
                ..
            } => {
                insert_asset_ref(asset, &mut refs);
            }
            _ => {}
        }
    }
    refs.into_values().collect()
}

fn collect_layer_asset_refs(layer: &Layer, refs: &mut BTreeMap<(AssetId, ContentHash), AssetRef>) {
    if let LayerContent::Image(image) = &layer.content {
        insert_asset_ref(&image.asset, refs);
    }
}

fn collect_component_asset_refs(
    component: &ComponentInstance,
    refs: &mut BTreeMap<(AssetId, ContentHash), AssetRef>,
) {
    if let Some(data_ref) = &component.data_ref {
        insert_asset_ref(data_ref, refs);
    }
    for value in component.slot_values.values() {
        if let ComponentSlotValue::Asset { asset } = value {
            insert_asset_ref(asset, refs);
        }
    }
    for manual in component.manual_override.values() {
        if let Some(asset) = &manual.asset {
            insert_asset_ref(asset, refs);
        }
    }
}

fn insert_asset_ref(asset: &AssetRef, refs: &mut BTreeMap<(AssetId, ContentHash), AssetRef>) {
    refs.insert(
        (asset.asset_id.clone(), asset.content_hash.clone()),
        asset.clone(),
    );
}
