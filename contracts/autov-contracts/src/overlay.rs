use crate::composition::{Composition, LayerContent};
use crate::content::{AssetRef, ContentHash};
use crate::error::{CoreError, CoreResult};
use crate::ids::{LayerId, SceneId};
use serde::{Deserialize, Serialize};

/// A rectangle in normalized canvas coordinates: `[x, x + width) × [y, y + height)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NormalizedRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OverlayRole {
    Text,
    Image,
    Crop,
    Mask,
    Magnify,
    Highlight,
}

pub const OVERLAY_EDIT_NOTE: &str = "覆盖编辑非源对象恢复";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OverlayTarget {
    Layer { layer_id: LayerId },
    Image { asset: AssetRef },
    VideoFrame { asset: AssetRef, frame_index: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OverlayEditReport {
    pub scene_id: SceneId,
    pub layer_id: LayerId,
    pub role: OverlayRole,
    pub target: Option<OverlayTarget>,
    pub source_hash: Option<ContentHash>,
    pub source_unchanged: bool,
    pub note: String,
}

pub fn overlay_edit_report(
    composition: &Composition,
    scene_id: &SceneId,
    layer_id: &LayerId,
) -> CoreResult<OverlayEditReport> {
    let scene = composition
        .scene(scene_id)
        .ok_or_else(|| CoreError::not_found(format!("overlay scene {scene_id} not found")))?;
    let layer = scene
        .layers
        .iter()
        .find(|layer| &layer.id == layer_id)
        .ok_or_else(|| CoreError::not_found(format!("overlay layer {layer_id} not found")))?;
    let role = layer.overlay_role.ok_or_else(|| {
        CoreError::validation(format!("layer {layer_id} is not a visual overlay"))
    })?;
    let target = layer.overlay_target.clone();
    let source_hash = match &target {
        Some(OverlayTarget::Image { asset }) | Some(OverlayTarget::VideoFrame { asset, .. }) => {
            Some(asset.content_hash.clone())
        }
        Some(OverlayTarget::Layer { layer_id }) => scene
            .layers
            .iter()
            .find(|source| &source.id == layer_id)
            .and_then(|source| match &source.content {
                LayerContent::Image(image) => Some(image.asset.content_hash.clone()),
                _ => None,
            }),
        None => None,
    };
    Ok(OverlayEditReport {
        scene_id: scene_id.clone(),
        layer_id: layer_id.clone(),
        role,
        target,
        source_hash,
        source_unchanged: true,
        note: OVERLAY_EDIT_NOTE.to_owned(),
    })
}

impl NormalizedRect {
    pub fn validate(&self) -> CoreResult<()> {
        if [self.x, self.y, self.width, self.height]
            .iter()
            .any(|value| !value.is_finite())
        {
            return Err(CoreError::validation(
                "normalized rectangle values must be finite",
            ));
        }
        if self.x < 0.0
            || self.y < 0.0
            || self.width <= 0.0
            || self.height <= 0.0
            || self.x + self.width > 1.0
            || self.y + self.height > 1.0
        {
            return Err(CoreError::validation(
                "normalized rectangle must be inside the unit canvas with positive size",
            ));
        }
        Ok(())
    }
}
