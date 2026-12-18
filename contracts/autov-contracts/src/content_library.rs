use crate::content::{Asset, ContentHash};
use crate::error::{CoreError, CoreResult};
use crate::ids::{AssetId, ProjectId, WorkspaceId};
use crate::project::validate_idempotency_key;
use serde::{Deserialize, Serialize};

/// Access scope of an asset. Workspace-scoped assets may be referenced by any
/// project in the same workspace; project-scoped assets are private to one
/// project. Scope never grants reading rights to another project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetAccessScope {
    Workspace,
    Project,
}

/// Why a project holds a reference to an asset version. The purpose is bound
/// at attach time and is not widened by later edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetReferencePurpose {
    Editing,
    Production,
}

impl AssetReferencePurpose {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Editing => "editing",
            Self::Production => "production",
        }
    }
}

/// Workspace-level access configuration for one asset. A missing record means
/// the conservative default: workspace-scoped, as created by the workspace
/// library/import paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetAccess {
    pub asset_id: AssetId,
    pub scope: AssetAccessScope,
    #[serde(default)]
    pub owner_project_id: Option<ProjectId>,
    pub updated_at_ms: i64,
}

impl AssetAccess {
    pub fn validate(&self) -> CoreResult<()> {
        if self.updated_at_ms <= 0 {
            return Err(CoreError::validation(
                "asset access update timestamp must be positive",
            ));
        }
        match (self.scope, &self.owner_project_id) {
            (AssetAccessScope::Workspace, None) | (AssetAccessScope::Project, Some(_)) => Ok(()),
            _ => Err(CoreError::validation(
                "asset access scope and owner project are inconsistent",
            )),
        }
    }

    pub fn permits_project(&self, project_id: &ProjectId) -> bool {
        match self.scope {
            AssetAccessScope::Workspace => true,
            AssetAccessScope::Project => self.owner_project_id.as_ref() == Some(project_id),
        }
    }
}

/// Mutable access configuration request. Setting a project scope makes the
/// asset private to that project; setting workspace scope removes the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetAssetAccessScopeRequest {
    pub workspace_id: WorkspaceId,
    pub asset_id: AssetId,
    pub scope: AssetAccessScope,
    #[serde(default)]
    pub owner_project_id: Option<ProjectId>,
    pub actor: String,
}

impl SetAssetAccessScopeRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor.trim().is_empty() {
            return Err(CoreError::validation(
                "asset access update actor must not be empty",
            ));
        }
        match (self.scope, &self.owner_project_id) {
            (AssetAccessScope::Workspace, None)
            | (AssetAccessScope::Project, Some(_)) => Ok(()),
            _ => Err(CoreError::validation(
                "project-scoped assets require an owner project; workspace-scoped assets require none",
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevokeAssetAccessRequest {
    pub workspace_id: WorkspaceId,
    pub asset_id: AssetId,
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchAssetLibraryRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub include_unavailable: bool,
}

/// One asset visible to the requesting project. `content_hash` is the
/// immutable asset version; `asset_id` remains the identity even when two
/// assets share a display name or the same content hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetLibraryEntry {
    pub asset: Asset,
    pub access_scope: AssetAccessScope,
    #[serde(default)]
    pub owner_project_id: Option<ProjectId>,
    pub available: bool,
}

/// Project reference to one immutable asset version. Copies, named-version
/// restores and backups create rows owned by the new project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectAssetReference {
    pub reference_id: String,
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
    pub purpose: AssetReferencePurpose,
    pub access_scope: AssetAccessScope,
    #[serde(default)]
    pub owner_project_id: Option<ProjectId>,
    pub attached_by: String,
    pub created_at_ms: i64,
}

impl ProjectAssetReference {
    pub fn validate(&self) -> CoreResult<()> {
        if self.reference_id.trim().is_empty() || self.attached_by.trim().is_empty() {
            return Err(CoreError::validation(
                "asset reference id and actor must not be empty",
            ));
        }
        if self.created_at_ms <= 0 {
            return Err(CoreError::validation(
                "asset reference created_at_ms must be positive",
            ));
        }
        match (self.access_scope, &self.owner_project_id) {
            (AssetAccessScope::Workspace, None) | (AssetAccessScope::Project, Some(_)) => Ok(()),
            _ => Err(CoreError::validation(
                "asset reference scope and owner project are inconsistent",
            )),
        }
    }
}

/// Idempotency receipt for an attach request. Keeping the full result makes a
/// replay stable even after the reference was detached and removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredAssetReferenceRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub request_key: String,
    pub request_digest: ContentHash,
    pub reference: ProjectAssetReference,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttachAssetRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
    pub purpose: AssetReferencePurpose,
    pub actor: String,
    pub request_key: String,
}

impl AttachAssetRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor.trim().is_empty() {
            return Err(CoreError::validation(
                "asset attach actor must not be empty",
            ));
        }
        validate_idempotency_key(&self.request_key)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachAssetResult {
    pub reference: ProjectAssetReference,
    pub created: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetachAssetRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
    pub purpose: AssetReferencePurpose,
    pub actor: String,
}

impl DetachAssetRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor.trim().is_empty() {
            return Err(CoreError::validation(
                "asset detach actor must not be empty",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetachAssetResult {
    pub reference: ProjectAssetReference,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListProjectAssetsRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
}

/// A project asset reference plus whether the current asset rights/scope still
/// allow new uses. Unavailable references are still returned so callers can
/// show affected positions after a revocation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectAssetEntry {
    pub reference: ProjectAssetReference,
    pub available: bool,
}
