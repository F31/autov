use crate::component::{ComponentInstance, ComponentOverrideProperty};
use crate::content::AssetRef;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{
    validate_identifier, AnimationId, ComponentInstanceId, LayerId, SceneId, TrackId, TrackItemId,
};
use crate::illustration::IllustrationKind;
use crate::time::{compare_time, RationalTime, TimeError, TimeInterval};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

pub const COMPOSITION_SCHEMA_VERSION: u32 = 7;
/// Version 1 remains readable and migrates losslessly.
pub const LEGACY_COMPOSITION_SCHEMA_VERSION: u32 = 1;
/// Version 2 added component instances but had no component-scoped manual locks.
pub const LEGACY_COMPOSITION_SCHEMA_VERSION_V2: u32 = 2;
/// Version 3 added component-scoped manual locks but had no manual overrides.
pub const LEGACY_COMPOSITION_SCHEMA_VERSION_V3: u32 = 3;
/// Version 4 added manual overrides but had no style override or animation intent.
pub const LEGACY_COMPOSITION_SCHEMA_VERSION_V4: u32 = 4;
/// Version 5 added style overrides and animation intents but had no override-property locks.
pub const LEGACY_COMPOSITION_SCHEMA_VERSION_V5: u32 = 5;
/// Version 6 added override-property locks but had no presentation illustration marker.
pub const LEGACY_COMPOSITION_SCHEMA_VERSION_V6: u32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn opaque(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn parse_hex(value: &str) -> CoreResult<Self> {
        let value = value.strip_prefix('#').ok_or_else(|| {
            CoreError::validation("color must start with '#' and contain RRGGBB or RRGGBBAA")
        })?;
        if value.len() != 6 && value.len() != 8 {
            return Err(CoreError::validation(
                "color must contain 6 or 8 hexadecimal digits",
            ));
        }
        let parse = |range: std::ops::Range<usize>| {
            u8::from_str_radix(&value[range], 16).map_err(|_| {
                CoreError::new(ErrorCode::ValidationFailed, "invalid hexadecimal color")
            })
        };
        Ok(Self {
            r: parse(0..2)?,
            g: parse(2..4)?,
            b: parse(4..6)?,
            a: if value.len() == 8 { parse(6..8)? } else { 255 },
        })
    }
}

impl Default for Color {
    fn default() -> Self {
        Self::opaque(0, 0, 0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub background: Color,
}

impl Canvas {
    pub fn new(width: u32, height: u32, background: Color) -> CoreResult<Self> {
        let canvas = Self {
            width,
            height,
            background,
        };
        canvas.validate()?;
        Ok(canvas)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.width == 0 || self.height == 0 || self.width > 16_384 || self.height > 16_384 {
            return Err(CoreError::validation(
                "canvas dimensions must be in 1..=16384",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub id: SceneId,
    pub duration: DurationSpec,
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub animations: Vec<Animation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DurationSpec {
    Fixed {
        duration: RationalTime,
    },
    Auto {
        #[serde(default)]
        min: Option<RationalTime>,
        #[serde(default)]
        max: Option<RationalTime>,
    },
}

impl DurationSpec {
    pub fn fixed(duration: RationalTime) -> CoreResult<Self> {
        if duration.ticks == 0 {
            return Err(CoreError::validation("scene duration must be positive"));
        }
        Ok(Self::Fixed { duration })
    }

    pub fn validate(&self) -> CoreResult<()> {
        match self {
            Self::Fixed { duration } => {
                duration.validate()?;
                if duration.ticks == 0 {
                    return Err(CoreError::validation("scene duration must be positive"));
                }
            }
            Self::Auto { min, max } => {
                if let Some(min) = min {
                    min.validate()?;
                }
                if let Some(max) = max {
                    max.validate()?;
                }
                if let (Some(min), Some(max)) = (min, max) {
                    if compare_time(*min, *max)? == Ordering::Greater {
                        return Err(CoreError::validation(
                            "auto duration minimum exceeds maximum",
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub id: LayerId,
    #[serde(default)]
    pub parent: Option<LayerId>,
    #[serde(default)]
    pub transform: Transform,
    pub opacity: f32,
    pub content: LayerContent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LayerContent {
    Text(TextLayer),
    Rect(RectLayer),
    Image(ImageLayer),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Transform {
    pub x: f32,
    pub y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub rotation_deg: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_deg: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextLayer {
    pub text: String,
    pub font_family: String,
    #[serde(default)]
    pub font_fallbacks: Vec<String>,
    pub font_size: f32,
    pub color: Color,
    #[serde(default)]
    pub max_width: Option<f32>,
    #[serde(default)]
    pub line_height: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RectLayer {
    pub width: f32,
    pub height: f32,
    pub color: Color,
    #[serde(default)]
    pub corner_radius: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImageLayer {
    pub asset: AssetRef,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Animation {
    pub id: AnimationId,
    pub target_id: LayerId,
    pub property: AnimationProperty,
    pub keyframes: Vec<Keyframe>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnimationProperty {
    X,
    Y,
    Opacity,
    ScaleX,
    ScaleY,
    RotationDeg,
}

impl AnimationProperty {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Opacity => "opacity",
            Self::ScaleX => "scale_x",
            Self::ScaleY => "scale_y",
            Self::RotationDeg => "rotation_deg",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Keyframe {
    pub time: RationalTime,
    pub value: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PrimarySceneTrack {
    pub id: TrackId,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub locked: bool,
    pub placement: PlacementMode,
}

/// The only writable source of primary-scene placement. In `Sequential` mode
/// the array order and constraints are authoritative; in `Free` mode the
/// explicit starts/durations are authoritative. Scene itself never stores
/// order, placement mode or global placement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlacementMode {
    Sequential {
        ordered_refs: Vec<SceneId>,
        #[serde(default)]
        constraints: Vec<SequenceConstraint>,
    },
    Free {
        explicit_placements: Vec<ExplicitPlacement>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SequenceConstraint {
    Gap {
        after_scene: SceneId,
        duration: RationalTime,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExplicitPlacement {
    pub track_item_id: TrackItemId,
    pub scene_id: SceneId,
    pub start: RationalTime,
    pub duration: RationalTime,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub id: TrackId,
    pub kind: TrackKind,
    pub z_order: i32,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub items: Vec<TrackItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    Overlay,
    Audio,
    Caption,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrackItem {
    pub id: TrackItemId,
    pub source: TrackItemSource,
    pub start: RationalTime,
    pub duration: RationalTime,
    #[serde(default)]
    pub source_range: Option<TimeInterval>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrackItemSource {
    Scene { scene_id: SceneId },
    Asset { asset: AssetRef },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ManualLock {
    pub scene_id: SceneId,
    #[serde(default)]
    pub layer_id: Option<LayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_instance_id: Option<ComponentInstanceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subobject_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub override_property: Option<ComponentOverrideProperty>,
    pub property: LockedProperty,
}

impl ManualLock {
    /// Stable identity used for duplicate detection and command change reports.
    pub fn identity_key(&self) -> String {
        format!(
            "{}:{}:{}:{}:{}:{:?}:{:?}",
            self.scene_id,
            self.layer_id.as_ref().map(|id| id.as_str()).unwrap_or("-"),
            self.component_instance_id
                .as_ref()
                .map(|id| id.as_str())
                .unwrap_or("-"),
            self.slot_name.as_deref().unwrap_or("-"),
            self.subobject_id.as_deref().unwrap_or("-"),
            self.override_property,
            self.property
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LockedProperty {
    Duration,
    Transform,
    Opacity,
    Text,
    Geometry,
    ComponentSlot,
    ComponentData,
    ComponentOverride,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Composition {
    pub schema_version: u32,
    pub canvas: Canvas,
    pub scenes: Vec<Scene>,
    pub primary_scene_track: PrimarySceneTrack,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub components: Vec<ComponentInstance>,
    #[serde(default)]
    pub manual_locks: Vec<ManualLock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub illustration: Option<IllustrationKind>,
}

impl Composition {
    pub fn empty(canvas: Canvas) -> CoreResult<Self> {
        let composition = Self {
            schema_version: COMPOSITION_SCHEMA_VERSION,
            canvas,
            scenes: Vec::new(),
            primary_scene_track: PrimarySceneTrack {
                id: TrackId::new("primary-scene-track")?,
                muted: false,
                locked: false,
                placement: PlacementMode::Sequential {
                    ordered_refs: Vec::new(),
                    constraints: Vec::new(),
                },
            },
            tracks: Vec::new(),
            components: Vec::new(),
            manual_locks: Vec::new(),
            illustration: None,
        };
        composition.validate()?;
        Ok(composition)
    }

    pub fn scene(&self, scene_id: &SceneId) -> Option<&Scene> {
        self.scenes.iter().find(|scene| &scene.id == scene_id)
    }

    pub fn component(&self, instance_id: &ComponentInstanceId) -> Option<&ComponentInstance> {
        self.components
            .iter()
            .find(|component| &component.instance_id == instance_id)
    }

    /// Migrates a readable snapshot to the current schema version. Version 1
    /// has no component instances; version 2 has no component-scoped manual
    /// locks; version 3 has no manual subobject overrides; version 4 has no
    /// style override or animation intent. They migrate losslessly because
    /// they may not contain those newer fields.
    pub fn migrate_to_current(self) -> CoreResult<Self> {
        match self.schema_version {
            COMPOSITION_SCHEMA_VERSION => Ok(self),
            LEGACY_COMPOSITION_SCHEMA_VERSION => {
                if !self.components.is_empty()
                    || self.has_component_lock()
                    || self.has_component_override()
                    || self.has_style_or_animation_intent()
                    || self.illustration.is_some()
                {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedSchemaVersion,
                        "composition schema version 1 cannot contain component instances or newer component fields",
                    ));
                }
                Ok(Self {
                    schema_version: COMPOSITION_SCHEMA_VERSION,
                    ..self
                })
            }
            LEGACY_COMPOSITION_SCHEMA_VERSION_V2 => {
                if self.has_component_lock()
                    || self.has_component_override()
                    || self.has_style_or_animation_intent()
                    || self.illustration.is_some()
                {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedSchemaVersion,
                        "composition schema version 2 cannot contain component-scoped manual locks or newer component fields",
                    ));
                }
                Ok(Self {
                    schema_version: COMPOSITION_SCHEMA_VERSION,
                    ..self
                })
            }
            LEGACY_COMPOSITION_SCHEMA_VERSION_V3 => {
                if self.has_component_override()
                    || self.has_style_or_animation_intent()
                    || self.has_component_override_lock()
                    || self.illustration.is_some()
                {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedSchemaVersion,
                        "composition schema version 3 cannot contain manual overrides, style overrides, animation intents or override locks",
                    ));
                }
                Ok(Self {
                    schema_version: COMPOSITION_SCHEMA_VERSION,
                    ..self
                })
            }
            LEGACY_COMPOSITION_SCHEMA_VERSION_V4 => {
                if self.has_style_or_animation_intent()
                    || self.has_component_override_lock()
                    || self.illustration.is_some()
                {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedSchemaVersion,
                        "composition schema version 4 cannot contain style overrides, animation intents or override locks",
                    ));
                }
                Ok(Self {
                    schema_version: COMPOSITION_SCHEMA_VERSION,
                    ..self
                })
            }
            LEGACY_COMPOSITION_SCHEMA_VERSION_V5 => {
                if self.has_component_override_lock() || self.illustration.is_some() {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedSchemaVersion,
                        "composition schema version 5 cannot contain override-property locks or illustration markers",
                    ));
                }
                Ok(Self {
                    schema_version: COMPOSITION_SCHEMA_VERSION,
                    ..self
                })
            }
            LEGACY_COMPOSITION_SCHEMA_VERSION_V6 => {
                if self.illustration.is_some() {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedSchemaVersion,
                        "composition schema version 6 cannot contain illustration markers",
                    ));
                }
                Ok(Self {
                    schema_version: COMPOSITION_SCHEMA_VERSION,
                    ..self
                })
            }
            other => Err(CoreError::new(
                ErrorCode::UnsupportedSchemaVersion,
                format!(
                    "composition schema version {other} is not supported; expected {COMPOSITION_SCHEMA_VERSION}"
                ),
            )),
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        match self.schema_version {
            COMPOSITION_SCHEMA_VERSION => {}
            LEGACY_COMPOSITION_SCHEMA_VERSION => {
                if !self.components.is_empty()
                    || self.has_component_lock()
                    || self.has_component_override()
                    || self.has_style_or_animation_intent()
                    || self.illustration.is_some()
                {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedSchemaVersion,
                        "composition schema version 1 cannot contain component instances or newer component fields",
                    ));
                }
            }
            LEGACY_COMPOSITION_SCHEMA_VERSION_V2 => {
                if self.has_component_lock()
                    || self.has_component_override()
                    || self.has_style_or_animation_intent()
                    || self.illustration.is_some()
                {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedSchemaVersion,
                        "composition schema version 2 cannot contain component-scoped manual locks or newer component fields",
                    ));
                }
            }
            LEGACY_COMPOSITION_SCHEMA_VERSION_V3 => {
                if self.has_component_override()
                    || self.has_style_or_animation_intent()
                    || self.has_component_override_lock()
                    || self.illustration.is_some()
                {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedSchemaVersion,
                        "composition schema version 3 cannot contain manual overrides, style overrides, animation intents or override locks",
                    ));
                }
            }
            LEGACY_COMPOSITION_SCHEMA_VERSION_V4 => {
                if self.has_style_or_animation_intent()
                    || self.has_component_override_lock()
                    || self.illustration.is_some()
                {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedSchemaVersion,
                        "composition schema version 4 cannot contain style overrides, animation intents or override locks",
                    ));
                }
            }
            LEGACY_COMPOSITION_SCHEMA_VERSION_V5 => {
                if self.has_component_override_lock() || self.illustration.is_some() {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedSchemaVersion,
                        "composition schema version 5 cannot contain override-property locks or illustration markers",
                    ));
                }
            }
            LEGACY_COMPOSITION_SCHEMA_VERSION_V6 => {
                if self.illustration.is_some() {
                    return Err(CoreError::new(
                        ErrorCode::UnsupportedSchemaVersion,
                        "composition schema version 6 cannot contain illustration markers",
                    ));
                }
            }
            other => {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedSchemaVersion,
                    format!(
                        "composition schema version {other} is not supported; expected {COMPOSITION_SCHEMA_VERSION}"
                    ),
                ));
            }
        }
        self.canvas.validate()?;

        let mut scene_ids = HashSet::new();
        let mut layer_ids = HashSet::new();
        let mut layer_scene = HashMap::new();
        for scene in &self.scenes {
            if !scene_ids.insert(scene.id.clone()) {
                return Err(CoreError::validation(format!(
                    "duplicate scene id {}",
                    scene.id
                )));
            }
            scene.duration.validate()?;
            let mut animation_ids = HashSet::new();
            for layer in &scene.layers {
                if !layer_ids.insert(layer.id.clone()) {
                    return Err(CoreError::validation(format!(
                        "duplicate layer id {} across composition",
                        layer.id
                    )));
                }
                layer_scene.insert(layer.id.clone(), scene.id.clone());
                validate_layer(layer)?;
            }
            for animation in &scene.animations {
                if !animation_ids.insert(animation.id.clone()) {
                    return Err(CoreError::validation(format!(
                        "duplicate animation id {} in scene {}",
                        animation.id, scene.id
                    )));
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
                if animation.keyframes.is_empty() {
                    return Err(CoreError::validation(format!(
                        "animation {} must have at least one keyframe",
                        animation.id
                    )));
                }
                for pair in animation.keyframes.windows(2) {
                    pair[0].time.validate()?;
                    pair[1].time.validate()?;
                    if compare_time(pair[0].time, pair[1].time)? != Ordering::Less {
                        return Err(CoreError::validation(format!(
                            "animation {} keyframes must be strictly ordered by local time",
                            animation.id
                        )));
                    }
                }
                if let Some(last) = animation.keyframes.last() {
                    last.time.validate()?;
                }
            }
        }

        let mut component_ids = HashSet::new();
        for component in &self.components {
            component.validate()?;
            if !component_ids.insert(component.instance_id.clone()) {
                return Err(CoreError::validation(format!(
                    "duplicate component instance id {}",
                    component.instance_id
                )));
            }
            if !scene_ids.contains(&component.scene_id) {
                return Err(CoreError::validation(format!(
                    "component instance {} references unknown scene {}",
                    component.instance_id, component.scene_id
                )));
            }
        }

        for layer in self.scenes.iter().flat_map(|scene| scene.layers.iter()) {
            if let Some(parent) = &layer.parent {
                if !layer_ids.contains(parent) {
                    return Err(CoreError::validation(format!(
                        "layer {} references unknown parent {}",
                        layer.id, parent
                    )));
                }
                if parent == &layer.id {
                    return Err(CoreError::validation(format!(
                        "layer {} cannot parent itself",
                        layer.id
                    )));
                }
            }
        }

        self.validate_primary_track(&scene_ids)?;
        self.validate_other_tracks(&scene_ids)?;
        self.validate_locks(&scene_ids, &layer_ids)?;
        Ok(())
    }

    fn has_component_lock(&self) -> bool {
        self.manual_locks.iter().any(|lock| {
            lock.component_instance_id.is_some()
                || lock.slot_name.is_some()
                || lock.subobject_id.is_some()
                || lock.override_property.is_some()
                || matches!(
                    lock.property,
                    LockedProperty::ComponentSlot
                        | LockedProperty::ComponentData
                        | LockedProperty::ComponentOverride
                )
        })
    }

    fn has_component_override_lock(&self) -> bool {
        self.manual_locks.iter().any(|lock| {
            lock.property == LockedProperty::ComponentOverride
                || lock.subobject_id.is_some()
                || lock.override_property.is_some()
        })
    }

    fn has_component_override(&self) -> bool {
        self.components
            .iter()
            .any(|component| !component.manual_override.is_empty())
    }

    fn has_style_or_animation_intent(&self) -> bool {
        self.components.iter().any(|component| {
            component.style_override.is_some() || component.animation_intent.is_some()
        })
    }

    pub fn resolve_primary_timeline(&self) -> CoreResult<ResolvedTimeline> {
        self.validate()?;
        let mut scene_lookup = HashMap::new();
        for scene in &self.scenes {
            scene_lookup.insert(scene.id.clone(), scene);
        }
        let mut placements = Vec::new();
        match &self.primary_scene_track.placement {
            PlacementMode::Sequential {
                ordered_refs,
                constraints,
            } => {
                let mut cursor = RationalTime::zero();
                for (index, scene_id) in ordered_refs.iter().enumerate() {
                    let scene = scene_lookup.get(scene_id).ok_or_else(|| {
                        CoreError::validation(format!(
                            "primary sequential placement references unknown scene {}",
                            scene_id
                        ))
                    })?;
                    let duration = fixed_scene_duration(scene)?;
                    let start = cursor;
                    let end = start.checked_add(duration).map_err(time_to_core)?;
                    placements.push(ResolvedScenePlacement {
                        scene_id: scene_id.clone(),
                        start,
                        end,
                        duration,
                        placement_index: index,
                    });
                    cursor = end;
                    for constraint in constraints {
                        let SequenceConstraint::Gap {
                            after_scene,
                            duration: gap,
                        } = constraint;
                        if after_scene == scene_id {
                            gap.validate()?;
                            cursor = cursor.checked_add(*gap).map_err(time_to_core)?;
                        }
                    }
                }
            }
            PlacementMode::Free {
                explicit_placements,
            } => {
                for (index, placement) in explicit_placements.iter().enumerate() {
                    placement.start.validate()?;
                    placement.duration.validate()?;
                    if placement.duration.ticks == 0 {
                        return Err(CoreError::validation(
                            "free placement duration must be positive",
                        ));
                    }
                    let scene = scene_lookup.get(&placement.scene_id).ok_or_else(|| {
                        CoreError::validation(format!(
                            "free placement references unknown scene {}",
                            placement.scene_id
                        ))
                    })?;
                    let scene_duration = fixed_scene_duration(scene)?;
                    if compare_time(scene_duration, placement.duration)? != Ordering::Equal {
                        return Err(CoreError::validation(format!(
                            "free placement {} duration must equal scene {} duration",
                            placement.track_item_id, scene.id
                        )));
                    }
                    let end = placement
                        .start
                        .checked_add(placement.duration)
                        .map_err(time_to_core)?;
                    placements.push(ResolvedScenePlacement {
                        scene_id: placement.scene_id.clone(),
                        start: placement.start,
                        end,
                        duration: placement.duration,
                        placement_index: index,
                    });
                }
                placements.sort_by(|left, right| {
                    compare_time(left.start, right.start)
                        .unwrap_or(Ordering::Equal)
                        .then_with(|| left.placement_index.cmp(&right.placement_index))
                });
            }
        }
        let total_duration = placements.iter().map(|placement| placement.end).fold(
            RationalTime::zero(),
            |maximum, current| {
                compare_time(maximum, current)
                    .map(|ordering| {
                        if ordering == Ordering::Less {
                            current
                        } else {
                            maximum
                        }
                    })
                    .unwrap_or(maximum)
            },
        );
        Ok(ResolvedTimeline {
            placements,
            total_duration,
        })
    }

    fn validate_primary_track(&self, scene_ids: &HashSet<SceneId>) -> CoreResult<()> {
        let _track_id = &self.primary_scene_track.id;
        match &self.primary_scene_track.placement {
            PlacementMode::Sequential {
                ordered_refs,
                constraints,
            } => {
                let mut seen = HashSet::new();
                for scene_id in ordered_refs {
                    if !scene_ids.contains(scene_id) {
                        return Err(CoreError::validation(format!(
                            "primary sequential placement references unknown scene {}",
                            scene_id
                        )));
                    }
                    if !seen.insert(scene_id) {
                        return Err(CoreError::validation(format!(
                            "scene {} appears more than once in sequential placement",
                            scene_id
                        )));
                    }
                }
                for constraint in constraints {
                    match constraint {
                        SequenceConstraint::Gap {
                            after_scene,
                            duration,
                        } => {
                            duration.validate()?;
                            if !seen.contains(after_scene) {
                                return Err(CoreError::validation(format!(
                                    "sequence gap references scene {} that is not in the sequence",
                                    after_scene
                                )));
                            }
                        }
                    }
                }
            }
            PlacementMode::Free {
                explicit_placements,
            } => {
                let mut item_ids = HashSet::new();
                for placement in explicit_placements {
                    placement.start.validate()?;
                    placement.duration.validate()?;
                    if placement.duration.ticks == 0 {
                        return Err(CoreError::validation(
                            "free placement duration must be positive",
                        ));
                    }
                    if !scene_ids.contains(&placement.scene_id) {
                        return Err(CoreError::validation(format!(
                            "free placement references unknown scene {}",
                            placement.scene_id
                        )));
                    }
                    if !item_ids.insert(placement.track_item_id.clone()) {
                        return Err(CoreError::validation(format!(
                            "duplicate free placement track item id {}",
                            placement.track_item_id
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    fn validate_other_tracks(&self, scene_ids: &HashSet<SceneId>) -> CoreResult<()> {
        let mut track_ids = HashSet::new();
        track_ids.insert(self.primary_scene_track.id.clone());
        for track in &self.tracks {
            if !track_ids.insert(track.id.clone()) {
                return Err(CoreError::validation(format!(
                    "duplicate track id {}",
                    track.id
                )));
            }
            let mut item_ids = HashSet::new();
            for item in &track.items {
                item.start.validate()?;
                item.duration.validate()?;
                if !item_ids.insert(item.id.clone()) {
                    return Err(CoreError::validation(format!(
                        "duplicate track item id {}",
                        item.id
                    )));
                }
                if let Some(range) = item.source_range {
                    range.start.validate()?;
                    range.end.validate()?;
                    if compare_time(range.start, range.end)? != Ordering::Less {
                        return Err(CoreError::validation(format!(
                            "track item {} source_range must be a non-empty half-open interval",
                            item.id
                        )));
                    }
                }
                if let TrackItemSource::Scene { scene_id } = &item.source {
                    if !scene_ids.contains(scene_id) {
                        return Err(CoreError::validation(format!(
                            "track item {} references unknown scene {}",
                            item.id, scene_id
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    fn validate_locks(
        &self,
        scene_ids: &HashSet<SceneId>,
        layer_ids: &HashSet<LayerId>,
    ) -> CoreResult<()> {
        let mut seen = HashSet::new();
        for lock in &self.manual_locks {
            if !scene_ids.contains(&lock.scene_id) {
                return Err(CoreError::validation(format!(
                    "manual lock references unknown scene {}",
                    lock.scene_id
                )));
            }
            match lock.property {
                LockedProperty::ComponentSlot
                | LockedProperty::ComponentData
                | LockedProperty::ComponentOverride => {
                    if lock.layer_id.is_some() {
                        return Err(CoreError::validation(
                            "component manual lock must not reference a layer",
                        ));
                    }
                    let instance_id = lock.component_instance_id.as_ref().ok_or_else(|| {
                        CoreError::validation(
                            "component manual lock requires a component instance id",
                        )
                    })?;
                    let instance = self.component(instance_id).ok_or_else(|| {
                        CoreError::validation(format!(
                            "manual lock references unknown component instance {instance_id}"
                        ))
                    })?;
                    if instance.scene_id != lock.scene_id {
                        return Err(CoreError::validation(format!(
                            "manual lock scene {} does not match component instance {} scene {}",
                            lock.scene_id, instance_id, instance.scene_id
                        )));
                    }
                    if lock.property == LockedProperty::ComponentSlot {
                        let slot_name = lock.slot_name.as_deref().ok_or_else(|| {
                            CoreError::validation("component slot manual lock requires a slot name")
                        })?;
                        if lock.subobject_id.is_some() || lock.override_property.is_some() {
                            return Err(CoreError::validation(
                                "component slot manual lock must not name an override target",
                            ));
                        }
                        validate_identifier(slot_name).map_err(|_| {
                            CoreError::validation(
                                "component slot manual lock requires a bounded ASCII slot name",
                            )
                        })?;
                    } else if lock.property == LockedProperty::ComponentData {
                        if lock.slot_name.is_some()
                            || lock.subobject_id.is_some()
                            || lock.override_property.is_some()
                        {
                            return Err(CoreError::validation(
                                "component data manual lock must not name a slot or override target",
                            ));
                        }
                    } else {
                        if lock.slot_name.is_some() {
                            return Err(CoreError::validation(
                                "component override manual lock must not name a slot",
                            ));
                        }
                        let subobject_id = lock.subobject_id.as_deref().ok_or_else(|| {
                            CoreError::validation(
                                "component override manual lock requires a subobject id",
                            )
                        })?;
                        validate_identifier(subobject_id).map_err(|_| {
                            CoreError::validation(
                                "component override manual lock requires a bounded ASCII subobject id",
                            )
                        })?;
                        if !instance
                            .stable_subobject_ids
                            .iter()
                            .any(|id| id == subobject_id)
                        {
                            return Err(CoreError::validation(format!(
                                "component override manual lock references unknown subobject {subobject_id:?}"
                            )));
                        }
                        if lock.override_property.is_none() {
                            return Err(CoreError::validation(
                                "component override manual lock requires an override property",
                            ));
                        }
                    }
                }
                _ => {
                    if lock.component_instance_id.is_some()
                        || lock.slot_name.is_some()
                        || lock.subobject_id.is_some()
                        || lock.override_property.is_some()
                    {
                        return Err(CoreError::validation(
                            "native manual lock must not reference a component target",
                        ));
                    }
                    if let Some(layer_id) = &lock.layer_id {
                        if !layer_ids.contains(layer_id) {
                            return Err(CoreError::validation(format!(
                                "manual lock references unknown layer {}",
                                layer_id
                            )));
                        }
                    }
                }
            }
            let key = lock.identity_key();
            if !seen.insert(key) {
                return Err(CoreError::validation("duplicate manual lock"));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ResolvedTimeline {
    pub placements: Vec<ResolvedScenePlacement>,
    pub total_duration: RationalTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ResolvedScenePlacement {
    pub scene_id: SceneId,
    pub start: RationalTime,
    pub end: RationalTime,
    pub duration: RationalTime,
    pub placement_index: usize,
}

fn fixed_scene_duration(scene: &Scene) -> CoreResult<RationalTime> {
    match &scene.duration {
        DurationSpec::Fixed { duration } => {
            duration.validate()?;
            Ok(*duration)
        }
        DurationSpec::Auto { .. } => Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            format!(
                "scene {} uses automatic duration; M0 requires resolved fixed durations",
                scene.id
            ),
        )),
    }
}

fn validate_layer(layer: &Layer) -> CoreResult<()> {
    if !layer.opacity.is_finite() || !(0.0..=1.0).contains(&layer.opacity) {
        return Err(CoreError::validation(format!(
            "layer {} opacity must be finite and in 0..=1",
            layer.id
        )));
    }
    let transform = &layer.transform;
    if ![
        transform.x,
        transform.y,
        transform.scale_x,
        transform.scale_y,
        transform.rotation_deg,
    ]
    .iter()
    .all(|value| value.is_finite())
    {
        return Err(CoreError::validation(format!(
            "layer {} transform values must be finite",
            layer.id
        )));
    }
    if transform.scale_x == 0.0 || transform.scale_y == 0.0 {
        return Err(CoreError::validation(format!(
            "layer {} scale must be non-zero",
            layer.id
        )));
    }
    match &layer.content {
        LayerContent::Text(text) => {
            if text.font_family.trim().is_empty()
                || !text.font_size.is_finite()
                || text.font_size <= 0.0
            {
                return Err(CoreError::validation(format!(
                    "layer {} text needs a font family and positive finite font_size",
                    layer.id
                )));
            }
            if text
                .max_width
                .is_some_and(|width| !width.is_finite() || width <= 0.0)
            {
                return Err(CoreError::validation(format!(
                    "layer {} max_width must be positive and finite",
                    layer.id
                )));
            }
        }
        LayerContent::Rect(rect) => {
            if !rect.width.is_finite()
                || !rect.height.is_finite()
                || rect.width < 0.0
                || rect.height < 0.0
            {
                return Err(CoreError::validation(format!(
                    "layer {} rectangle dimensions must be non-negative and finite",
                    layer.id
                )));
            }
        }
        LayerContent::Image(image) => {
            if !image.width.is_finite()
                || !image.height.is_finite()
                || image.width <= 0.0
                || image.height <= 0.0
            {
                return Err(CoreError::validation(format!(
                    "layer {} image dimensions must be positive and finite",
                    layer.id
                )));
            }
        }
    }
    Ok(())
}

fn time_to_core(error: TimeError) -> CoreError {
    CoreError::from(error)
}
