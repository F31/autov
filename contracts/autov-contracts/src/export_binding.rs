use crate::draft::{DraftKind, DraftTarget};
use crate::error::{CoreError, CoreResult};
use crate::ids::{DraftId, ProjectId, RevisionId, WorkspaceId};
use serde::{Deserialize, Serialize};

/// Snapshot used by the export dialog: the persisted head plus the requesting
/// actor's unsaved drafts. It never contains EditorContext or draft payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportDraftItem {
    pub draft_id: DraftId,
    pub kind: DraftKind,
    pub target: DraftTarget,
    pub draft_seq: u64,
    pub base_revision_id: RevisionId,
    pub updated_at_ms: i64,
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrepareExportRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
}

impl PrepareExportRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation("export actor must not be empty"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparedExport {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub head_revision_id: RevisionId,
    pub head_revision_number: u64,
    pub scene_count: u32,
    pub duration_ms: u64,
    pub draft_count: u32,
    #[serde(default)]
    pub drafts: Vec<ExportDraftItem>,
    pub requires_draft_confirmation: bool,
    pub empty: bool,
    pub prepared_at_ms: i64,
}

/// Confirms one fixed revision for export. `expected_head_revision_id` is the
/// head shown to the user before selection; if the project moved to a newer
/// head, selecting that old head (or an unseen newer revision) requires a
/// fresh selection. An explicitly selected older historical revision remains
/// usable without silently moving to the head.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmExportRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub revision_id: RevisionId,
    pub expected_head_revision_id: RevisionId,
    #[serde(default)]
    pub continue_with_drafts: bool,
}

impl ConfirmExportRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation("export actor must not be empty"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportBinding {
    pub binding_id: String,
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub revision_id: RevisionId,
    pub revision_number: u64,
    pub head_revision_id: RevisionId,
    #[serde(default)]
    pub ignored_draft_ids: Vec<DraftId>,
    pub drafts_acknowledged: bool,
    pub created_at_ms: i64,
}
