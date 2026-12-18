use crate::component::{
    ComponentInstance, ComponentOverrideProperty, ComponentOverrideValue, ComponentSlotValue,
};
use crate::composition::{Animation, Composition, Layer, ManualLock, PlacementMode, Transform};
use crate::content::{ArtifactKind, ArtifactRef, AssetRef, ContentHash};
use crate::error::{CoreError, CoreResult};
use crate::ids::{
    AnimationId, ComponentInstanceId, LayerId, ProjectId, RevisionId, SceneId, WorkspaceId,
};
use crate::time::{Fps, RationalTime};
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
}

impl VideoGoalSpec {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: None,
            target_fps: None,
            target_width: None,
            target_height: None,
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
        Ok(())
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
    AddManualLock {
        lock: ManualLock,
    },
    RemoveManualLock {
        lock: ManualLock,
    },
    InstantiateComponent {
        instance: ComponentInstance,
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
