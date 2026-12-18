use crate::draft::ProjectDraftSummary;
use crate::editor::ProjectResumePosition;
use crate::error::{CoreError, CoreResult};
use crate::ids::{ProjectId, WorkspaceId};
use crate::project::{Project, ProjectState};
use serde::{Deserialize, Serialize};

/// R4 project-card query. The actor scopes private drafts and resume positions;
/// project visibility itself remains governed by the workspace/project owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListProjectsRequest {
    pub workspace_id: WorkspaceId,
    pub actor_id: String,
    #[serde(default)]
    pub states: Vec<ProjectState>,
    #[serde(default)]
    pub drafts_only: bool,
}

impl ListProjectsRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation(
                "project list actor must not be empty",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResumeProjectRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
}

impl ResumeProjectRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation(
                "project resume actor must not be empty",
            ));
        }
        Ok(())
    }
}

/// A project entry plus only the requesting actor's private editing state.
/// `writable` is derived from the authoritative project state; archived and
/// recycled projects may be inspected and restored but are not writable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectCard {
    pub project: Project,
    #[serde(default)]
    pub draft_summary: Option<ProjectDraftSummary>,
    #[serde(default)]
    pub resume_position: Option<ProjectResumePosition>,
    pub writable: bool,
}
