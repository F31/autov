use crate::content::ContentHash;
use crate::draft::DraftTarget;
use crate::error::{CoreError, CoreResult};
use crate::ids::{DraftId, ProjectId, ProposalId, RevisionId, SceneId, WorkspaceId};
use crate::project::{validate_idempotency_key, ChangedObject, CompositionCommand, Revision};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalDisposition {
    Pending,
    Adopted,
    Dismissed,
    Superseded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeProposalProvenance {
    pub recipe_id: String,
    pub recipe_version: String,
    pub recipe_hash: ContentHash,
}

impl RecipeProposalProvenance {
    pub fn validate(&self) -> CoreResult<()> {
        if self.recipe_id.trim().is_empty()
            || self.recipe_id.len() > 4096
            || self.recipe_version.trim().is_empty()
            || self.recipe_version.len() > 4096
        {
            return Err(CoreError::validation(
                "proposal recipe provenance requires a bounded recipe id and version",
            ));
        }
        Ok(())
    }
}

impl ProposalDisposition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Adopted => "adopted",
            Self::Dismissed => "dismissed",
            Self::Superseded => "superseded",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalInputDraft {
    pub draft_id: DraftId,
    pub draft_seq: u64,
    pub content_digest: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewChangeRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub base_revision_id: RevisionId,
    pub targets: Vec<DraftTarget>,
    #[serde(default)]
    pub input_drafts: Vec<DraftId>,
    pub commands: Vec<CompositionCommand>,
}

impl PreviewChangeRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation("proposal actor must not be empty"));
        }
        if self.targets.is_empty() {
            return Err(CoreError::validation(
                "a proposal must bind at least one target",
            ));
        }
        if self.commands.is_empty() {
            return Err(CoreError::validation(
                "a proposal must contain at least one command",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewChangeResult {
    pub proposal_id: ProposalId,
    pub targets: Vec<DraftTarget>,
    pub base_revision_id: RevisionId,
    pub command_digest: ContentHash,
    pub input_drafts: Vec<ProposalInputDraft>,
    pub changed_objects: Vec<ChangedObject>,
    pub affected_scene_ids: Vec<SceneId>,
    pub warnings: Vec<String>,
    pub missing_requirements: Vec<String>,
    pub disposition: ProposalDisposition,
    #[serde(default)]
    pub recipe: Option<RecipeProposalProvenance>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalRecord {
    pub proposal_id: ProposalId,
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub base_revision_id: RevisionId,
    pub targets: Vec<DraftTarget>,
    pub input_drafts: Vec<ProposalInputDraft>,
    pub commands: Vec<CompositionCommand>,
    pub command_digest: ContentHash,
    pub changed_objects: Vec<ChangedObject>,
    pub affected_scene_ids: Vec<SceneId>,
    pub warnings: Vec<String>,
    pub missing_requirements: Vec<String>,
    pub disposition: ProposalDisposition,
    pub adopted_revision_id: Option<RevisionId>,
    pub adopted_unchanged: bool,
    pub consumed_drafts: Vec<ProposalInputDraft>,
    pub adopted_changed_objects: Vec<ChangedObject>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    #[serde(default)]
    pub recipe: Option<RecipeProposalProvenance>,
}

impl ProposalRecord {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation("proposal actor must not be empty"));
        }
        if self.targets.is_empty() {
            return Err(CoreError::validation(
                "a proposal must bind at least one target",
            ));
        }
        if self.commands.is_empty() {
            return Err(CoreError::validation(
                "a proposal must contain at least one command",
            ));
        }
        if self.disposition == ProposalDisposition::Adopted
            && self.adopted_revision_id.is_none()
            && !self.adopted_unchanged
        {
            return Err(CoreError::validation(
                "an adopted proposal must record a revision or an unchanged result",
            ));
        }
        if let Some(recipe) = &self.recipe {
            recipe.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdoptProposalRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub proposal_id: ProposalId,
    pub expected_base_revision_id: RevisionId,
    #[serde(default)]
    pub expected_input_drafts: Vec<ProposalInputDraft>,
    pub idempotency_key: String,
}

impl AdoptProposalRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation("proposal actor must not be empty"));
        }
        validate_idempotency_key(&self.idempotency_key)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdoptProposalResult {
    pub proposal: ProposalRecord,
    pub revision: Option<Revision>,
    pub unchanged: bool,
    pub consumed_drafts: Vec<ProposalInputDraft>,
    pub changed_objects: Vec<ChangedObject>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DismissProposalRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub proposal_id: ProposalId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredProposalAdoption {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub idempotency_key: String,
    pub request_digest: ContentHash,
    pub proposal_id: ProposalId,
    pub created_at_ms: i64,
}
