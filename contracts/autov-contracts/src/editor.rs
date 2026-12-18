use crate::error::{CoreError, CoreResult};
use crate::ids::{
    validate_identifier, ProjectId, RevisionId, SceneId, ScriptSegmentId, TrackId, TrackItemId,
    WorkspaceId,
};
use crate::time::RationalTime;
use serde::{Deserialize, Serialize};

pub const EDITOR_POSITION_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorView {
    Brief,
    Storyboard,
    Animation,
    Timeline,
}

/// Durable subset of EditorContext. Transient text ranges and request
/// generations remain window/session state and are intentionally not stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EditorSelection {
    ProjectRoot,
    Scene {
        scene_id: SceneId,
    },
    Object {
        scene_id: SceneId,
        object_id: String,
    },
    Segment {
        segment_id: ScriptSegmentId,
    },
    Clip {
        track_id: TrackId,
        clip_id: Option<TrackItemId>,
    },
}

impl EditorSelection {
    pub fn validate(&self) -> CoreResult<()> {
        if let Self::Object { object_id, .. } = self {
            validate_identifier(object_id)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectResumePosition {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub revision_id: RevisionId,
    pub view: EditorView,
    pub selection: EditorSelection,
    pub playhead: RationalTime,
    pub schema_version: u32,
    pub updated_at_ms: i64,
}

impl ProjectResumePosition {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation(
                "editor position actor must not be empty",
            ));
        }
        if self.schema_version != EDITOR_POSITION_SCHEMA_VERSION {
            return Err(CoreError::new(
                crate::error::ErrorCode::UnsupportedSchemaVersion,
                format!(
                    "editor position schema version {} is not supported; expected {EDITOR_POSITION_SCHEMA_VERSION}",
                    self.schema_version
                ),
            ));
        }
        self.selection.validate()?;
        self.playhead
            .validate()
            .map_err(|error| CoreError::validation(error.to_string()))?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveResumePositionRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub revision_id: RevisionId,
    pub view: EditorView,
    pub selection: EditorSelection,
    pub playhead: RationalTime,
}

impl SaveResumePositionRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation(
                "editor position actor must not be empty",
            ));
        }
        self.selection.validate()?;
        self.playhead
            .validate()
            .map_err(|error| CoreError::validation(error.to_string()))?;
        Ok(())
    }
}
