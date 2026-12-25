use crate::canonical::{canonical_json, sha256_hex};
use crate::composition::Composition;
use crate::content::{ArtifactRef, AssetRef, ContentHash};
use crate::content_library::AssetReferencePurpose;
use crate::draft::{
    validate_draft_payload, DraftKind, DraftTarget, DRAFT_SCHEMA_VERSION, MAX_DRAFT_ASSET_REFS,
};
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{AssetId, DraftId, NamedVersionId, ProjectId, RevisionId, WorkspaceId};
use crate::project::{
    validate_idempotency_key, ProjectOrigin, ProjectState, Revision, VideoGoalSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const PROJECT_BACKUP_FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectBackupRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    #[serde(default)]
    pub selected_draft_ids: Vec<DraftId>,
    pub actor: String,
}

impl ProjectBackupRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor.trim().is_empty() {
            return Err(CoreError::validation(
                "project backup actor must not be empty",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestoreProjectBackupRequest {
    pub workspace_id: WorkspaceId,
    pub backup: ProjectBackup,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub name: Option<String>,
    pub actor: String,
}

impl RestoreProjectBackupRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor.trim().is_empty() {
            return Err(CoreError::validation(
                "project backup restore actor must not be empty",
            ));
        }
        if self.workspace_id != self.backup.workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "project backup may only be restored into its workspace",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupRevision {
    pub source_revision_id: RevisionId,
    pub revision_number: u64,
    pub parent_revision_number: Option<u64>,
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
#[serde(deny_unknown_fields)]
pub struct BackupNamedVersion {
    pub source_version_id: NamedVersionId,
    pub label: String,
    pub revision_number: u64,
    pub created_by: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupDraft {
    pub source_draft_id: DraftId,
    pub actor_id: String,
    pub kind: DraftKind,
    pub target: DraftTarget,
    pub base_revision_number: u64,
    pub draft_seq: u64,
    pub schema_version: u32,
    pub payload: serde_json::Value,
    #[serde(default)]
    pub asset_refs: Vec<AssetRef>,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupAssetReference {
    pub source_reference_id: String,
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
    pub purpose: AssetReferencePurpose,
    pub attached_by: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectBackup {
    pub format_version: u32,
    pub created_at_ms: i64,
    pub workspace_id: WorkspaceId,
    pub source_project_id: ProjectId,
    pub source_head_revision_id: RevisionId,
    pub name: String,
    pub goal: VideoGoalSpec,
    pub state: ProjectState,
    pub recycled_from_state: Option<ProjectState>,
    pub metadata_version: u64,
    pub aggregate_version: u64,
    pub head_revision_number: u64,
    pub project_created_at_ms: i64,
    pub project_updated_at_ms: i64,
    pub revisions: Vec<BackupRevision>,
    pub named_versions: Vec<BackupNamedVersion>,
    pub drafts: Vec<BackupDraft>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asset_references: Vec<BackupAssetReference>,
    pub required_assets: Vec<AssetRef>,
    pub required_artifacts: Vec<ArtifactRef>,
    pub required_content_hashes: Vec<ContentHash>,
    pub manifest_hash: ContentHash,
}

impl ProjectBackup {
    pub fn compute_manifest_hash(&self) -> CoreResult<ContentHash> {
        let mut value = serde_json::to_value(self).map_err(|error| {
            CoreError::validation(format!("project backup is not serializable: {error}"))
        })?;
        if let Some(object) = value.as_object_mut() {
            object.remove("manifest_hash");
        }
        let canonical = canonical_json(&value)?;
        ContentHash::new(sha256_hex(canonical.as_bytes()))
    }

    pub fn seal_manifest(&mut self) -> CoreResult<()> {
        self.manifest_hash = self.compute_manifest_hash()?;
        Ok(())
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.format_version != PROJECT_BACKUP_FORMAT_VERSION {
            return Err(CoreError::new(
                ErrorCode::UnsupportedSchemaVersion,
                format!(
                    "unsupported project backup format version {}",
                    self.format_version
                ),
            ));
        }
        if self.manifest_hash != self.compute_manifest_hash()? {
            return Err(CoreError::validation(
                "project backup manifest hash does not match its content",
            ));
        }
        if self.name.trim().is_empty() {
            return Err(CoreError::validation(
                "project backup project name must not be empty",
            ));
        }
        self.goal.validate()?;
        if self.metadata_version == 0 || self.aggregate_version == 0 {
            return Err(CoreError::validation(
                "project backup versions must be positive",
            ));
        }
        let recycled_consistent = match self.state {
            ProjectState::Recycled => {
                self.recycled_from_state.is_some()
                    && self.recycled_from_state != Some(ProjectState::Recycled)
            }
            _ => self.recycled_from_state.is_none(),
        };
        if !recycled_consistent {
            return Err(CoreError::validation(
                "project backup recycled_from_state is inconsistent with project state",
            ));
        }
        validate_revision_history(self)?;
        validate_named_versions(self)?;
        validate_drafts(self)?;
        validate_backup_asset_references(self)?;
        validate_required_content(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RestoreProjectBackupResult {
    pub project: crate::project::Project,
    pub revisions: Vec<Revision>,
    pub named_versions: Vec<crate::project::NamedVersion>,
    pub drafts: Vec<crate::draft::EditingDraft>,
    #[serde(default)]
    pub asset_references: Vec<crate::content_library::ProjectAssetReference>,
    pub origin: ProjectOrigin,
}

fn validate_revision_history(backup: &ProjectBackup) -> CoreResult<()> {
    if backup.revisions.is_empty() {
        return Err(CoreError::validation(
            "project backup must contain at least one revision",
        ));
    }
    let mut source_ids = BTreeSet::new();
    for (index, revision) in backup.revisions.iter().enumerate() {
        let expected_number = u64::try_from(index + 1)
            .map_err(|_| CoreError::validation("project backup revision count overflow"))?;
        if revision.revision_number != expected_number {
            return Err(CoreError::validation(
                "project backup revisions must be contiguous and start at revision 1",
            ));
        }
        let expected_parent = if expected_number == 1 {
            None
        } else {
            Some(expected_number - 1)
        };
        if revision.parent_revision_number != expected_parent {
            return Err(CoreError::validation(
                "project backup revision parent chain is invalid",
            ));
        }
        if !source_ids.insert(revision.source_revision_id.clone()) {
            return Err(CoreError::validation(
                "project backup contains duplicate source revision ids",
            ));
        }
        revision.composition.validate()?;
        if let Some(key) = &revision.idempotency_key {
            validate_idempotency_key(key)?;
        }
    }
    if backup.head_revision_number != backup.revisions.len() as u64 {
        return Err(CoreError::validation(
            "project backup head revision number must match its full revision history",
        ));
    }
    let head = backup
        .revisions
        .last()
        .ok_or_else(|| CoreError::validation("project backup must contain a head revision"))?;
    if head.source_revision_id != backup.source_head_revision_id {
        return Err(CoreError::validation(
            "project backup source head revision does not match its history",
        ));
    }
    Ok(())
}

fn validate_named_versions(backup: &ProjectBackup) -> CoreResult<()> {
    let revision_numbers = backup
        .revisions
        .iter()
        .map(|revision| revision.revision_number)
        .collect::<BTreeSet<_>>();
    let mut source_ids = BTreeSet::new();
    for version in &backup.named_versions {
        if !revision_numbers.contains(&version.revision_number) {
            return Err(CoreError::validation(
                "project backup named version references a missing revision",
            ));
        }
        if version.label.trim().is_empty() {
            return Err(CoreError::validation(
                "project backup named version label must not be empty",
            ));
        }
        if !source_ids.insert(version.source_version_id.clone()) {
            return Err(CoreError::validation(
                "project backup contains duplicate named version source ids",
            ));
        }
    }
    Ok(())
}

fn validate_drafts(backup: &ProjectBackup) -> CoreResult<()> {
    let revision_numbers = backup
        .revisions
        .iter()
        .map(|revision| revision.revision_number)
        .collect::<BTreeSet<_>>();
    let mut source_ids = BTreeSet::new();
    for draft in &backup.drafts {
        if !revision_numbers.contains(&draft.base_revision_number) {
            return Err(CoreError::validation(
                "project backup draft references a missing base revision",
            ));
        }
        if draft.actor_id.trim().is_empty() {
            return Err(CoreError::validation(
                "project backup draft actor must not be empty",
            ));
        }
        if draft.draft_seq == 0 {
            return Err(CoreError::validation(
                "project backup draft sequence must be positive",
            ));
        }
        if draft.schema_version != DRAFT_SCHEMA_VERSION {
            return Err(CoreError::new(
                ErrorCode::UnsupportedSchemaVersion,
                "project backup contains an unsupported draft schema version",
            ));
        }
        if draft.asset_refs.len() > MAX_DRAFT_ASSET_REFS {
            return Err(CoreError::validation(
                "project backup draft has too many asset references",
            ));
        }
        validate_draft_payload(&draft.payload)?;
        if !source_ids.insert(draft.source_draft_id.clone()) {
            return Err(CoreError::validation(
                "project backup contains duplicate source draft ids",
            ));
        }
    }
    Ok(())
}

fn validate_backup_asset_references(backup: &ProjectBackup) -> CoreResult<()> {
    let mut keys = BTreeSet::new();
    for reference in &backup.asset_references {
        if reference.source_reference_id.trim().is_empty()
            || reference.attached_by.trim().is_empty()
            || reference.created_at_ms <= 0
        {
            return Err(CoreError::validation(
                "project backup asset reference is incomplete",
            ));
        }
        if !keys.insert((
            reference.asset_id.clone(),
            reference.content_hash.clone(),
            reference.purpose,
        )) {
            return Err(CoreError::validation(
                "project backup contains duplicate asset references",
            ));
        }
    }
    Ok(())
}

fn validate_required_content(backup: &ProjectBackup) -> CoreResult<()> {
    let mut asset_keys = BTreeSet::new();
    let mut expected_hashes = BTreeSet::new();
    for asset in &backup.required_assets {
        if !asset_keys.insert((asset.asset_id.clone(), asset.content_hash.clone())) {
            return Err(CoreError::validation(
                "project backup contains duplicate asset references",
            ));
        }
        expected_hashes.insert(asset.content_hash.clone());
    }
    for reference in &backup.asset_references {
        if !asset_keys.contains(&(reference.asset_id.clone(), reference.content_hash.clone())) {
            return Err(CoreError::validation(
                "project backup asset reference is missing from its required assets",
            ));
        }
    }
    let mut artifact_keys = BTreeSet::new();
    for artifact in &backup.required_artifacts {
        if !artifact_keys.insert((artifact.artifact_id.clone(), artifact.content_hash.clone())) {
            return Err(CoreError::validation(
                "project backup contains duplicate artifact references",
            ));
        }
        expected_hashes.insert(artifact.content_hash.clone());
    }
    let provided_hashes = backup
        .required_content_hashes
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    if provided_hashes.len() != backup.required_content_hashes.len()
        || provided_hashes != expected_hashes
    {
        return Err(CoreError::validation(
            "project backup required content hashes do not match its references",
        ));
    }
    Ok(())
}
