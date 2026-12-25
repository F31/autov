use crate::component::{
    ComponentInstance, ComponentOverrideProperty, ComponentOverrideValue, ComponentSlotValue,
};
use crate::composition::{
    Animation, Composition, Layer, ManualLock, PlacementMode, Track, TrackItem, Transform,
};
use crate::content::{ArtifactKind, ArtifactRef, AssetRef, ContentHash};
use crate::error::{CoreError, CoreResult};
use crate::ids::{
    AnimationId, ComponentInstanceId, LayerId, NamedVersionId, ProjectId, RevisionId, SceneId,
    TrackId, TrackItemId, WorkspaceId,
};
use crate::time::{Fps, PlaybackSpeed, RationalTime, TimeInterval};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoGoalSpec {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub target_fps: Option<Fps>,
    #[serde(default)]
    pub target_width: Option<u32>,
    #[serde(default)]
    pub target_height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_duration: Option<RationalTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub narration_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle_enabled: Option<bool>,
}

impl VideoGoalSpec {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: None,
            target_fps: None,
            target_width: None,
            target_height: None,
            target_duration: None,
            audience: None,
            style: None,
            narration_enabled: None,
            subtitle_enabled: None,
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.title.trim().is_empty() {
            return Err(CoreError::validation("video goal title must not be empty"));
        }
        if self.target_width == Some(0) || self.target_height == Some(0) {
            return Err(CoreError::validation(
                "video goal target dimensions must be positive",
            ));
        }
        if let Some(fps) = self.target_fps {
            fps.validate()?;
        }
        if let Some(duration) = self.target_duration {
            duration.validate()?;
            if duration.ticks <= 0 {
                return Err(CoreError::validation(
                    "video goal target duration must be positive",
                ));
            }
        }
        for (name, value) in [("audience", &self.audience), ("style", &self.style)] {
            if let Some(text) = value {
                if text.trim().is_empty() || text.chars().count() > 200 {
                    return Err(CoreError::validation(format!(
                        "video goal {name} must be 1-200 characters"
                    )));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectState {
    Active,
    Archived,
    Recycled,
}

impl ProjectState {
    pub const fn is_writable(self) -> bool {
        matches!(self, Self::Active)
    }
}

/// Project head and goal are owned by the project component. A revision is an
/// immutable snapshot; head moves only by CAS.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub project_id: ProjectId,
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub goal: VideoGoalSpec,
    pub head_revision_id: RevisionId,
    pub head_revision_number: u64,
    pub aggregate_version: u64,
    pub state: ProjectState,
    pub metadata_version: u64,
    pub recycled_from_state: Option<ProjectState>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Revision {
    pub revision_id: RevisionId,
    pub project_id: ProjectId,
    pub revision_number: u64,
    pub parent_revision_id: Option<RevisionId>,
    pub composition: Composition,
    #[serde(default)]
    pub adopted_artifacts: Vec<ArtifactRef>,
    #[serde(default)]
    pub command_digest: Option<ContentHash>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pack_document_pins: Vec<crate::pack_document::PackDocumentPin>,
    pub created_at_ms: i64,
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateProjectRequest {
    pub workspace_id: WorkspaceId,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    pub name: String,
    pub goal: VideoGoalSpec,
    #[serde(default)]
    pub initial_composition: Option<Composition>,
    #[serde(default)]
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectCreateResult {
    pub project: Project,
    pub initial_revision: Revision,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenameProjectRequest {
    pub project_id: ProjectId,
    pub expected_metadata_version: u64,
    pub name: String,
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateProjectGoalRequest {
    pub project_id: ProjectId,
    pub expected_metadata_version: u64,
    pub goal: VideoGoalSpec,
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetProjectStateRequest {
    pub project_id: ProjectId,
    pub expected_metadata_version: u64,
    pub target_state: ProjectState,
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NameRevisionRequest {
    pub project_id: ProjectId,
    #[serde(default)]
    pub revision_id: Option<RevisionId>,
    pub label: String,
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedVersion {
    pub version_id: NamedVersionId,
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub label: String,
    pub created_by: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectOriginKind {
    Copy,
    NamedVersion,
    Backup,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectOrigin {
    pub project_id: ProjectId,
    pub source_project_id: ProjectId,
    pub source_revision_id: RevisionId,
    pub source_kind: ProjectOriginKind,
    pub source_named_version_id: Option<NamedVersionId>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForkProjectRequest {
    pub workspace_id: WorkspaceId,
    pub source_project_id: ProjectId,
    #[serde(default)]
    pub source_revision_id: Option<RevisionId>,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub name: Option<String>,
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RestoreNamedVersionRequest {
    pub workspace_id: WorkspaceId,
    pub source_project_id: ProjectId,
    pub version_id: NamedVersionId,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub name: Option<String>,
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectCopyResult {
    pub project: Project,
    pub initial_revision: Revision,
    pub origin: ProjectOrigin,
}

/// A command batch is applied atomically to a base revision. Order inside the
/// batch is semantic and preserved in the command digest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApplyCommandsRequest {
    pub project_id: ProjectId,
    pub base_revision_id: RevisionId,
    pub idempotency_key: String,
    pub commands: Vec<CompositionCommand>,
    #[serde(default)]
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewCommandsRequest {
    pub project_id: ProjectId,
    pub base_revision_id: RevisionId,
    pub commands: Vec<CompositionCommand>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RevisionDiff {
    pub base_revision_id: RevisionId,
    pub before_hash: ContentHash,
    pub after_hash: ContentHash,
    pub changed_objects: Vec<ChangedObject>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewCommandsResult {
    pub project_id: ProjectId,
    pub base_revision_id: RevisionId,
    pub command_digest: ContentHash,
    pub diff: RevisionDiff,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UndoLastCommandRequest {
    pub project_id: ProjectId,
    pub base_revision_id: RevisionId,
    pub idempotency_key: String,
    #[serde(default)]
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdoptPreparedArtifactsRequest {
    pub project_id: ProjectId,
    pub base_revision_id: RevisionId,
    pub idempotency_key: String,
    pub artifacts: Vec<ArtifactRef>,
    #[serde(default)]
    pub commands: Vec<CompositionCommand>,
    #[serde(default)]
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangedObject {
    pub kind: String,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandResult {
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub revision_number: u64,
    pub parent_revision_id: RevisionId,
    pub command_digest: ContentHash,
    pub changed_objects: Vec<ChangedObject>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdoptPreparedArtifactsResult {
    pub project: Project,
    pub revision: Revision,
    pub changed_objects: Vec<ChangedObject>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub enum CompositionCommand {
    SetCanvas {
        width: u32,
        height: u32,
        background: crate::composition::Color,
    },
    AddScene {
        scene_id: SceneId,
        duration: RationalTime,
    },
    RemoveScene {
        scene_id: SceneId,
    },
    SetSceneDuration {
        scene_id: SceneId,
        duration: RationalTime,
    },
    AddLayer {
        scene_id: SceneId,
        layer: Layer,
    },
    RemoveLayer {
        scene_id: SceneId,
        layer_id: LayerId,
    },
    SetLayerText {
        scene_id: SceneId,
        layer_id: LayerId,
        text: String,
    },
    SetLayerTransform {
        scene_id: SceneId,
        layer_id: LayerId,
        transform: Transform,
    },
    SetLayerOpacity {
        scene_id: SceneId,
        layer_id: LayerId,
        opacity: f32,
    },
    SetLayerAsset {
        scene_id: SceneId,
        layer_id: LayerId,
        asset: AssetRef,
    },
    SetLayerClipRect {
        scene_id: SceneId,
        layer_id: LayerId,
        clip_rect: Option<crate::overlay::NormalizedRect>,
    },
    AddOverlay {
        scene_id: SceneId,
        overlay: Layer,
    },
    SetLayerOverlayRole {
        scene_id: SceneId,
        layer_id: LayerId,
        overlay_role: Option<crate::overlay::OverlayRole>,
    },
    AddOverlayRect {
        scene_id: SceneId,
        layer_id: LayerId,
        role: crate::overlay::OverlayRole,
        transform: Transform,
        width: f32,
        height: f32,
        color: crate::composition::Color,
        corner_radius: f32,
    },
    AddOverlayMagnify {
        scene_id: SceneId,
        source_layer_id: LayerId,
        layer_id: LayerId,
        scale: f32,
        clip_rect: Option<crate::overlay::NormalizedRect>,
    },
    SetOverlayTarget {
        scene_id: SceneId,
        layer_id: LayerId,
        target: Option<crate::overlay::OverlayTarget>,
    },
    AddAnimation {
        scene_id: SceneId,
        animation: Animation,
    },
    RemoveAnimation {
        scene_id: SceneId,
        animation_id: AnimationId,
    },
    SetPrimaryPlacement {
        placement: PlacementMode,
    },
    SetTrackItemTiming {
        track_id: TrackId,
        item_id: TrackItemId,
        start: RationalTime,
        duration: RationalTime,
    },
    SetTrackItemSourceRange {
        track_id: TrackId,
        item_id: TrackItemId,
        source_range: Option<TimeInterval>,
    },
    SetTrackItemSpeed {
        track_id: TrackId,
        item_id: TrackItemId,
        speed: PlaybackSpeed,
    },
    SetTrackFlags {
        track_id: TrackId,
        muted: bool,
        locked: bool,
    },
    AddTrack {
        track: Track,
    },
    RemoveTrack {
        track_id: TrackId,
    },
    AddTrackItem {
        track_id: TrackId,
        item: TrackItem,
    },
    RemoveTrackItem {
        track_id: TrackId,
        item_id: TrackItemId,
    },
    AddManualLock {
        lock: ManualLock,
    },
    RemoveManualLock {
        lock: ManualLock,
    },
    SetCueBinding {
        binding: crate::time_model::CueTimeBinding,
    },
    RemoveCueBinding {
        binding_id: String,
    },
    InstantiateComponent {
        instance: ComponentInstance,
    },
    RemoveComponentInstance {
        instance_id: ComponentInstanceId,
    },
    SetComponentSlot {
        instance_id: ComponentInstanceId,
        slot_name: String,
        value: ComponentSlotValue,
    },
    SetComponentDataRef {
        instance_id: ComponentInstanceId,
        data_ref: Option<AssetRef>,
    },
    DetachComponent {
        instance_id: ComponentInstanceId,
        preview_hash: ContentHash,
    },
    SetComponentOverride {
        instance_id: ComponentInstanceId,
        subobject_id: String,
        property: ComponentOverrideProperty,
        value: ComponentOverrideValue,
    },
    ClearComponentOverride {
        instance_id: ComponentInstanceId,
        subobject_id: String,
        property: ComponentOverrideProperty,
    },
    SetComponentStyleOverride {
        instance_id: ComponentInstanceId,
        style_id: String,
    },
    ClearComponentStyleOverride {
        instance_id: ComponentInstanceId,
    },
    SetComponentAnimationIntent {
        instance_id: ComponentInstanceId,
        intent_id: String,
    },
    ClearComponentAnimationIntent {
        instance_id: ComponentInstanceId,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdoptedArtifactSummary {
    pub artifact_id: String,
    pub kind: ArtifactKind,
}

impl ApplyCommandsRequest {
    pub fn validate_envelope(&self) -> CoreResult<()> {
        validate_idempotency_key(&self.idempotency_key)?;
        if self.commands.is_empty() {
            return Err(CoreError::validation(
                "a command batch must contain at least one command",
            ));
        }
        Ok(())
    }
}

pub fn validate_idempotency_key(value: &str) -> CoreResult<()> {
    if value.is_empty() || value.len() > 255 {
        return Err(CoreError::validation(
            "idempotency keys must be 1..=255 bytes",
        ));
    }
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b':' | b'.'))
    {
        return Err(CoreError::validation(
            "idempotency keys may contain only ASCII letters, digits, '_', '-', ':' and '.'",
        ));
    }
    Ok(())
}
