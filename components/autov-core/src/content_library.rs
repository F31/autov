use crate::content_refs::composition_asset_refs;
use crate::ids::short_hash;
use crate::project::ensure_project_writable;
use crate::transaction::within_transaction;
use autov_contracts::canonical::canonical_hash;
use autov_contracts::composition::Composition;
use autov_contracts::content::{AssetRef, ContentHash, RightsStatus, RightsUse};
use autov_contracts::content_library::{
    AssetAccess, AssetAccessScope, AssetLibraryEntry, AssetReferencePurpose, AttachAssetRequest,
    AttachAssetResult, DetachAssetRequest, DetachAssetResult, ListProjectAssetsRequest,
    ProjectAssetEntry, ProjectAssetReference, RevokeAssetAccessRequest, SearchAssetLibraryRequest,
    SetAssetAccessScopeRequest, StoredAssetReferenceRequest,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{AssetId, ProjectId, WorkspaceId};
use autov_contracts::ports::{Repositories, UnitOfWork};
use serde::Serialize;

pub fn search_asset_library(
    uow: &mut dyn UnitOfWork,
    request: &SearchAssetLibraryRequest,
) -> CoreResult<Vec<AssetLibraryEntry>> {
    let query = request.query.trim().to_lowercase();
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        if project.workspace_id != request.workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "asset library search targets a different workspace",
            ));
        }
        let mut entries = Vec::new();
        for asset in repositories.content().list_assets()? {
            let access = effective_access(repositories, &asset.asset_id)?;
            if !access.permits_project(&request.project_id) {
                continue;
            }
            if !query.is_empty() && !asset_matches(&asset.asset_id, &asset, &access, &query) {
                continue;
            }
            let available = asset_available(&asset.rights);
            if !available && !request.include_unavailable {
                continue;
            }
            entries.push(AssetLibraryEntry {
                access_scope: access.scope,
                owner_project_id: access.owner_project_id,
                available,
                asset,
            });
        }
        entries.sort_by(|left, right| {
            left.asset
                .created_at_ms
                .cmp(&right.asset.created_at_ms)
                .then_with(|| {
                    left.asset
                        .asset_id
                        .as_str()
                        .cmp(right.asset.asset_id.as_str())
                })
        });
        Ok(entries)
    })
}

pub fn set_asset_access_scope(
    uow: &mut dyn UnitOfWork,
    request: &SetAssetAccessScopeRequest,
    now_ms: i64,
) -> CoreResult<AssetAccess> {
    request.validate()?;
    within_transaction(uow, |repositories| {
        if repositories
            .content()
            .get_asset(&request.asset_id)?
            .is_none()
        {
            return Err(CoreError::not_found(format!(
                "asset {} not found",
                request.asset_id
            )));
        }
        if let Some(owner_project_id) = &request.owner_project_id {
            let owner = repositories
                .projects()
                .get_project(owner_project_id)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::MissingInput,
                        format!("asset owner project {owner_project_id} was not found"),
                    )
                })?;
            if owner.workspace_id != request.workspace_id {
                return Err(CoreError::new(
                    ErrorCode::WorkspaceMismatch,
                    "asset owner project belongs to a different workspace",
                ));
            }
            ensure_project_writable(&owner)?;
        }
        let access = AssetAccess {
            asset_id: request.asset_id.clone(),
            scope: request.scope,
            owner_project_id: request.owner_project_id.clone(),
            updated_at_ms: now_ms,
        };
        access.validate()?;
        repositories.content().upsert_asset_access(&access)?;
        Ok(access)
    })
}

pub fn revoke_asset_access(
    uow: &mut dyn UnitOfWork,
    request: &RevokeAssetAccessRequest,
) -> CoreResult<autov_contracts::content::Asset> {
    if request.actor.trim().is_empty() {
        return Err(CoreError::validation(
            "asset revocation actor must not be empty",
        ));
    }
    within_transaction(uow, |repositories| {
        let mut asset = repositories
            .content()
            .get_asset(&request.asset_id)?
            .ok_or_else(|| CoreError::not_found(format!("asset {} not found", request.asset_id)))?;
        if asset.rights.access_right == RightsStatus::Rejected
            && asset.rights.use_right == RightsStatus::Rejected
        {
            return Ok(asset);
        }
        asset.rights.status = RightsStatus::Rejected;
        asset.rights.access_right = RightsStatus::Rejected;
        asset.rights.use_right = RightsStatus::Rejected;
        if !repositories.content().update_asset(&asset)? {
            return Err(CoreError::not_found(format!(
                "asset {} disappeared during revocation",
                request.asset_id
            )));
        }
        Ok(asset)
    })
}

pub fn attach_asset(
    uow: &mut dyn UnitOfWork,
    request: &AttachAssetRequest,
    now_ms: i64,
) -> CoreResult<AttachAssetResult> {
    request.validate()?;
    let digest = ContentHash::new(canonical_hash(&AttachAssetDigest {
        workspace_id: &request.workspace_id,
        project_id: &request.project_id,
        asset_id: &request.asset_id,
        content_hash: &request.content_hash,
        purpose: request.purpose,
        actor: &request.actor,
    })?)?;
    within_transaction(uow, |repositories| {
        if let Some(stored) = repositories.content().get_asset_reference_request(
            &request.workspace_id,
            &request.project_id,
            &request.actor,
            &request.request_key,
        )? {
            if stored.request_digest != digest {
                return Err(CoreError::idempotency_conflict(
                    "asset attach request key was reused with different parameters",
                ));
            }
            return Ok(AttachAssetResult {
                reference: stored.reference,
                created: false,
            });
        }
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        if project.workspace_id != request.workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "asset attach project belongs to a different workspace",
            ));
        }
        ensure_project_writable(&project)?;
        let asset = repositories
            .content()
            .get_asset(&request.asset_id)?
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::MissingInput,
                    format!("asset {} was not found", request.asset_id),
                )
                .with_stage("content.attach")
            })?;
        if asset.content_hash != request.content_hash {
            return Err(CoreError::validation(format!(
                "asset {} version does not match the requested content hash",
                request.asset_id
            ))
            .with_details(serde_json::json!({
                "reason": "asset_version_mismatch",
                "asset_id": request.asset_id.as_str(),
            })));
        }
        asset
            .rights
            .check_uses(&[RightsUse::Access, RightsUse::Use])
            .map_err(|error| {
                error.with_details(serde_json::json!({
                    "reason": "asset_rights_unavailable",
                    "asset_id": request.asset_id.as_str(),
                }))
            })?;
        let access = effective_access(repositories, &request.asset_id)?;
        if !access.permits_project(&request.project_id) {
            return Err(CoreError::authorization_required(format!(
                "asset {} is restricted to another project",
                request.asset_id
            ))
            .with_details(serde_json::json!({
                "reason": "asset_not_in_project_scope",
                "asset_id": request.asset_id.as_str(),
                "project_id": request.project_id.as_str(),
            })));
        }
        let now_reference = repositories.content().get_asset_reference_by_key(
            &request.workspace_id,
            &request.project_id,
            &request.asset_id,
            &request.content_hash,
            request.purpose,
        )?;
        let created = now_reference.is_none();
        let reference = match now_reference {
            Some(existing) => existing,
            None => {
                let reference = ProjectAssetReference {
                    reference_id: asset_reference_id_for(
                        &request.project_id,
                        &request.asset_id,
                        request.purpose,
                    ),
                    workspace_id: request.workspace_id.clone(),
                    project_id: request.project_id.clone(),
                    asset_id: request.asset_id.clone(),
                    content_hash: request.content_hash.clone(),
                    purpose: request.purpose,
                    access_scope: access.scope,
                    owner_project_id: access.owner_project_id.clone(),
                    attached_by: request.actor.clone(),
                    created_at_ms: now_ms,
                };
                reference.validate()?;
                repositories.content().insert_asset_reference(&reference)?;
                reference
            }
        };
        repositories
            .content()
            .insert_asset_reference_request(&StoredAssetReferenceRequest {
                workspace_id: request.workspace_id.clone(),
                project_id: request.project_id.clone(),
                actor_id: request.actor.clone(),
                request_key: request.request_key.clone(),
                request_digest: digest,
                reference: reference.clone(),
                created_at_ms: now_ms,
            })?;
        Ok(AttachAssetResult { reference, created })
    })
}

pub fn detach_asset(
    uow: &mut dyn UnitOfWork,
    request: &DetachAssetRequest,
) -> CoreResult<DetachAssetResult> {
    request.validate()?;
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        if project.workspace_id != request.workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "asset detach project belongs to a different workspace",
            ));
        }
        ensure_project_writable(&project)?;
        let reference = repositories
            .content()
            .get_asset_reference_by_key(
                &request.workspace_id,
                &request.project_id,
                &request.asset_id,
                &request.content_hash,
                request.purpose,
            )?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "asset {} is not referenced by project {}",
                    request.asset_id, request.project_id
                ))
            })?;
        let removed = repositories
            .content()
            .delete_asset_reference(&reference.reference_id)?;
        Ok(DetachAssetResult { reference, removed })
    })
}

pub fn list_project_assets(
    uow: &mut dyn UnitOfWork,
    request: &ListProjectAssetsRequest,
) -> CoreResult<Vec<ProjectAssetEntry>> {
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        if project.workspace_id != request.workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "project asset list targets a different workspace",
            ));
        }
        let mut entries = Vec::new();
        for reference in repositories
            .content()
            .list_asset_references(&request.workspace_id, &request.project_id)?
        {
            let available = repositories
                .content()
                .get_asset(&reference.asset_id)?
                .is_some_and(|asset| asset_available(&asset.rights))
                && effective_access(repositories, &reference.asset_id)?
                    .permits_project(&request.project_id);
            entries.push(ProjectAssetEntry {
                reference,
                available,
            });
        }
        Ok(entries)
    })
}

/// Validates that an asset reference may be used for a new composition edit.
/// Explicitly revoked rights and explicit cross-project scope always block;
/// legacy assets without an access record and with conservative default rights
/// remain usable by the existing editing paths.
pub(crate) fn ensure_asset_reference_usable(
    repositories: &mut dyn Repositories,
    project_id: &ProjectId,
    asset: &AssetRef,
) -> CoreResult<()> {
    let stored = repositories
        .content()
        .get_asset(&asset.asset_id)?
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::MissingInput,
                format!("referenced asset {} is missing", asset.asset_id),
            )
            .with_stage("project.references")
        })?;
    if stored.content_hash != asset.content_hash {
        return Err(CoreError::validation(format!(
            "referenced asset {} hash mismatch",
            asset.asset_id
        )));
    }
    if stored.rights.access_right == RightsStatus::Rejected
        || stored.rights.use_right == RightsStatus::Rejected
    {
        return Err(CoreError::authorization_required(format!(
            "asset {} access was revoked",
            asset.asset_id
        ))
        .with_details(serde_json::json!({
            "reason": "asset_access_revoked",
            "asset_id": asset.asset_id.as_str(),
            "project_id": project_id.as_str(),
        })));
    }
    let access = effective_access(repositories, &asset.asset_id)?;
    if !access.permits_project(project_id) {
        return Err(CoreError::authorization_required(format!(
            "asset {} is restricted to another project",
            asset.asset_id
        ))
        .with_details(serde_json::json!({
            "reason": "asset_not_in_project_scope",
            "asset_id": asset.asset_id.as_str(),
            "project_id": project_id.as_str(),
        })));
    }
    Ok(())
}

/// Copies the references used by a source revision's composition into a new
/// project. Project-private assets cannot be inherited by the copy.
pub(crate) fn copy_revision_asset_references(
    repositories: &mut dyn Repositories,
    workspace_id: &WorkspaceId,
    source_project_id: &ProjectId,
    target_project_id: &ProjectId,
    composition: &Composition,
    actor: &str,
    now_ms: i64,
) -> CoreResult<()> {
    for asset in composition_asset_refs(composition) {
        for purpose in [
            AssetReferencePurpose::Editing,
            AssetReferencePurpose::Production,
        ] {
            let Some(source_reference) = repositories.content().get_asset_reference_by_key(
                workspace_id,
                source_project_id,
                &asset.asset_id,
                &asset.content_hash,
                purpose,
            )?
            else {
                continue;
            };
            let access = effective_access(repositories, &asset.asset_id)?;
            if !access.permits_project(target_project_id) {
                return Err(CoreError::authorization_required(format!(
                    "asset {} is private to its source project and cannot be inherited",
                    asset.asset_id
                ))
                .with_details(serde_json::json!({
                    "reason": "asset_scope_not_inherited",
                    "asset_id": asset.asset_id.as_str(),
                    "source_project_id": source_project_id.as_str(),
                })));
            }
            if repositories
                .content()
                .get_asset_reference_by_key(
                    workspace_id,
                    target_project_id,
                    &asset.asset_id,
                    &asset.content_hash,
                    purpose,
                )?
                .is_some()
            {
                continue;
            }
            let reference = ProjectAssetReference {
                reference_id: asset_reference_id_for(target_project_id, &asset.asset_id, purpose),
                workspace_id: workspace_id.clone(),
                project_id: target_project_id.clone(),
                asset_id: asset.asset_id.clone(),
                content_hash: asset.content_hash.clone(),
                purpose,
                access_scope: source_reference.access_scope,
                owner_project_id: source_reference.owner_project_id.clone(),
                attached_by: actor.to_owned(),
                created_at_ms: now_ms,
            };
            repositories.content().insert_asset_reference(&reference)?;
        }
    }
    Ok(())
}

pub(crate) fn effective_access(
    repositories: &mut dyn Repositories,
    asset_id: &AssetId,
) -> CoreResult<AssetAccess> {
    Ok(repositories
        .content()
        .get_asset_access(asset_id)?
        .unwrap_or(AssetAccess {
            asset_id: asset_id.clone(),
            scope: AssetAccessScope::Workspace,
            owner_project_id: None,
            updated_at_ms: 1,
        }))
}

fn asset_available(rights: &autov_contracts::content::RightsRecord) -> bool {
    rights.permits(RightsUse::Access) && rights.permits(RightsUse::Use)
}

fn asset_matches(
    asset_id: &AssetId,
    asset: &autov_contracts::content::Asset,
    access: &AssetAccess,
    query: &str,
) -> bool {
    asset_id.as_str().to_lowercase().contains(query)
        || asset
            .content_hash
            .as_str()
            .to_lowercase()
            .starts_with(query)
        || asset
            .original_name
            .as_deref()
            .is_some_and(|name| name.to_lowercase().contains(query))
        || match access.scope {
            AssetAccessScope::Workspace => query == "workspace",
            AssetAccessScope::Project => query == "project",
        }
}

pub(crate) fn asset_reference_id_for(
    project_id: &ProjectId,
    asset_id: &AssetId,
    purpose: AssetReferencePurpose,
) -> String {
    format!(
        "assetref-{}",
        short_hash(
            &[project_id.as_str(), asset_id.as_str(), purpose.as_str()],
            24
        )
    )
}

#[derive(Serialize)]
struct AttachAssetDigest<'a> {
    workspace_id: &'a WorkspaceId,
    project_id: &'a ProjectId,
    asset_id: &'a AssetId,
    content_hash: &'a ContentHash,
    purpose: AssetReferencePurpose,
    actor: &'a str,
}
