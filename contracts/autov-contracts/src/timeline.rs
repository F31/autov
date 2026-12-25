use crate::composition::{ResolvedScenePlacement, TrackItemSource, TrackKind};
use crate::error::{CoreError, CoreResult};
use crate::ids::{ProjectId, RevisionId, SceneId, TrackId, TrackItemId, WorkspaceId};
use crate::time::{PlaybackSpeed, RationalTime, TimeInterval};
use serde::{Deserialize, Serialize};

/// Read-only request for the Host-resolved timeline of a project revision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResolveTimelineRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<RevisionId>,
}

impl ResolveTimelineRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation("timeline actor must not be empty"));
        }
        Ok(())
    }
}

/// Host-resolved timeline projection. It is computed on demand and never
/// persisted or treated as a second source of timeline facts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ResolvedTimelineView {
    pub revision_id: RevisionId,
    pub total_duration: RationalTime,
    pub primary_scene_track: ResolvedPrimaryTimelineTrack,
    pub tracks: Vec<ResolvedTimelineTrack>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ResolvedPrimaryTimelineTrack {
    pub id: TrackId,
    pub muted: bool,
    pub locked: bool,
    pub placements: Vec<ResolvedScenePlacement>,
    pub gaps: Vec<ResolvedTimelineGap>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ResolvedTimelineGap {
    pub after_scene: SceneId,
    pub start: RationalTime,
    pub end: RationalTime,
    pub duration: RationalTime,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ResolvedTimelineTrack {
    pub id: TrackId,
    pub kind: TrackKind,
    pub z_order: i32,
    pub muted: bool,
    pub locked: bool,
    pub clips: Vec<ResolvedTimelineClip>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ResolvedTimelineClip {
    pub item_id: TrackItemId,
    pub source: TrackItemSource,
    pub start: RationalTime,
    pub end: RationalTime,
    pub duration: RationalTime,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_range: Option<TimeInterval>,
    #[serde(default)]
    pub speed: PlaybackSpeed,
}
