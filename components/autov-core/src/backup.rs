use crate::component_packs;
use crate::content_library::{
    asset_reference_id_for, effective_access, ensure_asset_reference_usable,
};
use crate::content_refs::composition_asset_refs;
use crate::ids::{draft_id_for, named_version_id_for, restored_project_id_for, revision_id_for};
use crate::project::{record_content_usage, validate_project_name};
use crate::transaction::within_transaction;
use autov_contracts::content::{ArtifactRef, AssetRef, ContentHash, RightsUse};
use autov_contracts::content_library::ProjectAssetReference;
use autov_contracts::draft::EditingDraft;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{ArtifactId, AssetId};
use autov_contracts::ports::{BlobStore, Repositories, UnitOfWork};
use autov_contracts::project::{NamedVersion, Project, ProjectOrigin, ProjectOriginKind, Revision};
use autov_contracts::project_backup::{
    BackupAssetReference, BackupDraft, BackupNamedVersion, BackupRevision, ProjectBackup,
    ProjectBackupRequest, RestoreProjectBackupRequest, RestoreProjectBackupResult,
    PROJECT_BACKUP_FORMAT_VERSION,
};
use std::collections::{BTreeMap, BTreeSet};

struct RequiredContent {
    assets: Vec<AssetRef>,
    artifacts: Vec<ArtifactRef>,
    content_hashes: Vec<ContentHash>,
}

pub fn create_project_backup(
    uow: &mut dyn UnitOfWork,
    blobs: &dyn BlobStore,
    request: &ProjectBackupRequest,
    now_ms: i64,
) -> CoreResult<ProjectBackup> {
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
                "project backup request belongs to a different workspace",
            ));
        }
        let source_revisions = repositories
            .revisions()
            .list_project_revisions(&project.project_id)?;
        let revision_number_by_id = source_revisions
            .iter()
            .map(|revision| (revision.revision_id.clone(), revision.revision_number))
            .collect::<BTreeMap<_, _>>();
        let head_revision = source_revisions
            .last()
            .ok_or_else(|| CoreError::validation("project has no revision history to back up"))?;
        if head_revision.revision_id != project.head_revision_id
            || head_revision.revision_number != project.head_revision_number
        {
            return Err(CoreError::validation(
                "project head does not match its latest revision",
            ));
        }
        let mut revisions = Vec::with_capacity(source_revisions.len());
        for revision in &source_revisions {
            if revision.project_id != project.project_id {
                return Err(CoreError::validation(
                    "project backup encountered a revision from another project",
                ));
            }
            let parent_revision_number = match &revision.parent_revision_id {
                Some(parent_id) => Some(revision_number_by_id.get(parent_id).copied().ok_or_else(
                    || {
                        CoreError::validation(format!(
                            "project revision {} references a missing parent",
                            revision.revision_number
                        ))
                    },
                )?),
                None => None,
            };
            revisions.push(BackupRevision {
                source_revision_id: revision.revision_id.clone(),
                revision_number: revision.revision_number,
                parent_revision_number,
                composition: revision.composition.clone(),
                adopted_artifacts: revision.adopted_artifacts.clone(),
                command_digest: revision.command_digest.clone(),
                idempotency_key: revision.idempotency_key.clone(),
                pack_document_pins: revision.pack_document_pins.clone(),
                created_at_ms: revision.created_at_ms,
                actor: revision.actor.clone(),
            });
        }

        let named_versions = repositories
            .projects()
            .list_named_versions(&project.project_id)?
            .into_iter()
            .map(|version| {
                let revision_number = revision_number_by_id
                    .get(&version.revision_id)
                    .copied()
                    .ok_or_else(|| {
                        CoreError::validation(format!(
                            "named version {} references a missing revision",
                            version.version_id
                        ))
                    })?;
                Ok(BackupNamedVersion {
                    source_version_id: version.version_id,
                    label: version.label,
                    revision_number,
                    created_by: version.created_by,
                    created_at_ms: version.created_at_ms,
                })
            })
            .collect::<CoreResult<Vec<_>>>()?;

        let mut draft_ids = request.selected_draft_ids.clone();
        draft_ids.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        draft_ids.dedup();
        let mut drafts = Vec::with_capacity(draft_ids.len());
        for draft_id in &draft_ids {
            let draft = repositories
                .projects()
                .get_editing_draft_by_id(draft_id)?
                .ok_or_else(|| {
                    CoreError::not_found(format!("selected draft {draft_id} not found"))
                })?;
            if draft.workspace_id != project.workspace_id || draft.project_id != project.project_id
            {
                return Err(CoreError::validation(format!(
                    "selected draft {draft_id} belongs to a different project"
                )));
            }
            if draft.actor_id != request.actor {
                return Err(CoreError::authorization_required(
                    "project backup may only select the requesting actor's drafts",
                ));
            }
            let base_revision_number = revision_number_by_id
                .get(&draft.base_revision_id)
                .copied()
                .ok_or_else(|| {
                    CoreError::validation(format!(
                        "selected draft {draft_id} references a missing base revision"
                    ))
                })?;
            draft.validate()?;
            drafts.push(BackupDraft {
                source_draft_id: draft.draft_id.clone(),
                actor_id: draft.actor_id.clone(),
                kind: draft.kind,
                target: draft.target.clone(),
                base_revision_number,
                draft_seq: draft.draft_seq,
                schema_version: draft.schema_version,
                payload: draft.payload.clone(),
                asset_refs: draft.asset_refs.clone(),
                updated_at_ms: draft.updated_at_ms,
            });
        }

        let asset_references = repositories
            .content()
            .list_asset_references(&project.workspace_id, &project.project_id)?
            .into_iter()
            .map(|reference| BackupAssetReference {
                source_reference_id: reference.reference_id,
                asset_id: reference.asset_id,
                content_hash: reference.content_hash,
                purpose: reference.purpose,
                attached_by: reference.attached_by,
                created_at_ms: reference.created_at_ms,
            })
            .collect::<Vec<_>>();
        let required = collect_required_content(&revisions, &drafts, &asset_references);
        validate_content_references(
            repositories,
            blobs,
            &required.assets,
            &required.artifacts,
            &required.content_hashes,
        )?;
        component_packs::validate_composition_component_state(
            repositories,
            &head_revision.composition,
        )?;

        let mut backup = ProjectBackup {
            format_version: PROJECT_BACKUP_FORMAT_VERSION,
            created_at_ms: now_ms,
            workspace_id: project.workspace_id.clone(),
            source_project_id: project.project_id.clone(),
            source_head_revision_id: project.head_revision_id.clone(),
            name: project.name.clone(),
            goal: project.goal.clone(),
            state: project.state,
            recycled_from_state: project.recycled_from_state,
            metadata_version: project.metadata_version,
            aggregate_version: project.aggregate_version,
            head_revision_number: project.head_revision_number,
            project_created_at_ms: project.created_at_ms,
            project_updated_at_ms: project.updated_at_ms,
            revisions,
            named_versions,
            drafts,
            asset_references,
            required_assets: required.assets,
            required_artifacts: required.artifacts,
            required_content_hashes: required.content_hashes,
            manifest_hash: ContentHash::from_bytes(b""),
        };
        backup.seal_manifest()?;
        backup.validate()?;
        Ok(backup)
    })
}

pub fn restore_project_backup(
    uow: &mut dyn UnitOfWork,
    blobs: &dyn BlobStore,
    request: &RestoreProjectBackupRequest,
    now_ms: i64,
) -> CoreResult<RestoreProjectBackupResult> {
    request.validate()?;
    request.backup.validate()?;
    let required = collect_required_content(
        &request.backup.revisions,
        &request.backup.drafts,
        &request.backup.asset_references,
    );
    if required.assets != request.backup.required_assets
        || required.artifacts != request.backup.required_artifacts
        || required.content_hashes != request.backup.required_content_hashes
    {
        return Err(CoreError::validation(
            "project backup references do not match its recorded content manifest",
        ));
    }
    within_transaction(uow, |repositories| {
        let project_id = match &request.project_id {
            Some(project_id) => project_id.clone(),
            None => {
                restored_project_id_for(&request.backup.source_project_id, &request.actor, now_ms)?
            }
        };
        if repositories.projects().get_project(&project_id)?.is_some() {
            return Err(CoreError::new(
                ErrorCode::AlreadyExists,
                format!("project {project_id} already exists"),
            ));
        }
        let name = request
            .name
            .as_deref()
            .unwrap_or(request.backup.name.as_str())
            .to_owned();
        validate_project_name(&name)?;
        if repositories
            .projects()
            .get_project(&request.backup.source_project_id)?
            .is_none()
        {
            return Err(CoreError::new(
                ErrorCode::MissingInput,
                "project backup source project is not present in this workspace",
            )
            .with_stage("project.backup"));
        }
        if repositories
            .revisions()
            .get_revision(&request.backup.source_head_revision_id)?
            .is_none()
        {
            return Err(CoreError::new(
                ErrorCode::MissingInput,
                "project backup source head revision is not present in this workspace",
            )
            .with_stage("project.backup"));
        }
        validate_content_references(
            repositories,
            blobs,
            &request.backup.required_assets,
            &request.backup.required_artifacts,
            &request.backup.required_content_hashes,
        )?;
        let backup_head = request
            .backup
            .revisions
            .last()
            .ok_or_else(|| CoreError::validation("project backup has no head revision"))?;
        component_packs::validate_composition_component_state(
            repositories,
            &backup_head.composition,
        )?;

        let revision_ids = request
            .backup
            .revisions
            .iter()
            .map(|revision| {
                Ok((
                    revision.revision_number,
                    revision_id_for(&project_id, revision.revision_number)?,
                ))
            })
            .collect::<CoreResult<BTreeMap<_, _>>>()?;
        let head_revision_id = revision_ids
            .get(&request.backup.head_revision_number)
            .cloned()
            .ok_or_else(|| {
                CoreError::validation("project backup head revision number is missing")
            })?;
        let project = Project {
            project_id: project_id.clone(),
            workspace_id: request.workspace_id.clone(),
            name,
            goal: request.backup.goal.clone(),
            head_revision_id: head_revision_id.clone(),
            head_revision_number: request.backup.head_revision_number,
            aggregate_version: request.backup.aggregate_version,
            state: request.backup.state,
            metadata_version: request.backup.metadata_version,
            recycled_from_state: request.backup.recycled_from_state,
            created_at_ms: request.backup.project_created_at_ms,
            updated_at_ms: request.backup.project_updated_at_ms,
        };
        repositories.projects().insert_project(&project)?;

        let mut restored_revisions = Vec::with_capacity(request.backup.revisions.len());
        let mut previous_composition = None;
        for backup_revision in &request.backup.revisions {
            let revision_id = revision_ids
                .get(&backup_revision.revision_number)
                .cloned()
                .ok_or_else(|| {
                    CoreError::validation("project backup revision mapping is incomplete")
                })?;
            let parent_revision_id = match backup_revision.parent_revision_number {
                Some(parent_number) => {
                    Some(revision_ids.get(&parent_number).cloned().ok_or_else(|| {
                        CoreError::validation(
                            "project backup revision parent mapping is incomplete",
                        )
                    })?)
                }
                None => None,
            };
            let revision = Revision {
                revision_id: revision_id.clone(),
                project_id: project_id.clone(),
                revision_number: backup_revision.revision_number,
                parent_revision_id,
                composition: backup_revision.composition.clone(),
                adopted_artifacts: backup_revision.adopted_artifacts.clone(),
                command_digest: backup_revision.command_digest.clone(),
                idempotency_key: backup_revision.idempotency_key.clone(),
                pack_document_pins: backup_revision.pack_document_pins.clone(),
                created_at_ms: backup_revision.created_at_ms,
                actor: backup_revision.actor.clone(),
            };
            repositories.revisions().insert_revision(&revision)?;
            let base_composition = previous_composition
                .as_ref()
                .unwrap_or(&revision.composition);
            record_content_usage(
                repositories,
                base_composition,
                &revision.composition,
                &project_id,
                &revision_id,
                now_ms,
            )?;
            previous_composition = Some(revision.composition.clone());
            restored_revisions.push(revision);
        }

        let mut restored_named_versions = Vec::with_capacity(request.backup.named_versions.len());
        for backup_version in &request.backup.named_versions {
            let revision_id = revision_ids
                .get(&backup_version.revision_number)
                .cloned()
                .ok_or_else(|| {
                    CoreError::validation(
                        "project backup named version references a missing revision",
                    )
                })?;
            let discriminator = format!(
                "{}#{}",
                backup_version.label, backup_version.source_version_id
            );
            let version_id = named_version_id_for(
                &project_id,
                &revision_id,
                &discriminator,
                &backup_version.created_by,
                now_ms,
            )?;
            let version = NamedVersion {
                version_id,
                project_id: project_id.clone(),
                revision_id,
                label: backup_version.label.clone(),
                created_by: backup_version.created_by.clone(),
                created_at_ms: backup_version.created_at_ms,
            };
            repositories.projects().insert_named_version(&version)?;
            restored_named_versions.push(version);
        }

        let mut restored_drafts = Vec::with_capacity(request.backup.drafts.len());
        for backup_draft in &request.backup.drafts {
            let base_revision_id = revision_ids
                .get(&backup_draft.base_revision_number)
                .cloned()
                .ok_or_else(|| {
                    CoreError::validation("project backup draft references a missing base revision")
                })?;
            let draft_id = draft_id_for(
                request.workspace_id.as_str(),
                &project_id,
                &backup_draft.actor_id,
                &format!("backup:{}", backup_draft.source_draft_id),
                now_ms,
            )?;
            let draft = EditingDraft {
                draft_id,
                workspace_id: request.workspace_id.clone(),
                project_id: project_id.clone(),
                actor_id: backup_draft.actor_id.clone(),
                kind: backup_draft.kind,
                target: backup_draft.target.clone(),
                base_revision_id,
                draft_seq: backup_draft.draft_seq,
                schema_version: backup_draft.schema_version,
                payload: backup_draft.payload.clone(),
                asset_refs: backup_draft.asset_refs.clone(),
                updated_at_ms: backup_draft.updated_at_ms,
            };
            draft.validate()?;
            repositories.projects().insert_editing_draft(&draft)?;
            restored_drafts.push(draft);
        }

        let mut restored_asset_references =
            Vec::with_capacity(request.backup.asset_references.len());
        for backup_reference in &request.backup.asset_references {
            let asset_ref = AssetRef {
                asset_id: backup_reference.asset_id.clone(),
                content_hash: backup_reference.content_hash.clone(),
            };
            ensure_asset_reference_usable(repositories, &project_id, &asset_ref)?;
            let asset = repositories
                .content()
                .get_asset(&backup_reference.asset_id)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::MissingInput,
                        format!(
                            "project backup asset {} is missing",
                            backup_reference.asset_id
                        ),
                    )
                })?;
            asset
                .rights
                .check_uses(&[RightsUse::Access, RightsUse::Use])?;
            let access = effective_access(repositories, &backup_reference.asset_id)?;
            let reference = ProjectAssetReference {
                reference_id: asset_reference_id_for(
                    &project_id,
                    &backup_reference.asset_id,
                    backup_reference.purpose,
                ),
                workspace_id: request.workspace_id.clone(),
                project_id: project_id.clone(),
                asset_id: backup_reference.asset_id.clone(),
                content_hash: backup_reference.content_hash.clone(),
                purpose: backup_reference.purpose,
                access_scope: access.scope,
                owner_project_id: access.owner_project_id,
                attached_by: request.actor.clone(),
                created_at_ms: now_ms,
            };
            if repositories
                .content()
                .get_asset_reference(&reference.reference_id)?
                .is_none()
            {
                repositories.content().insert_asset_reference(&reference)?;
            }
            restored_asset_references.push(reference);
        }

        let origin = ProjectOrigin {
            project_id: project_id.clone(),
            source_project_id: request.backup.source_project_id.clone(),
            source_revision_id: request.backup.source_head_revision_id.clone(),
            source_kind: ProjectOriginKind::Backup,
            source_named_version_id: None,
            created_at_ms: now_ms,
        };
        repositories.projects().insert_origin(&origin)?;

        Ok(RestoreProjectBackupResult {
            project,
            revisions: restored_revisions,
            named_versions: restored_named_versions,
            drafts: restored_drafts,
            asset_references: restored_asset_references,
            origin,
        })
    })
}

fn collect_required_content(
    revisions: &[BackupRevision],
    drafts: &[BackupDraft],
    asset_references: &[BackupAssetReference],
) -> RequiredContent {
    let mut assets = BTreeMap::<(AssetId, ContentHash), AssetRef>::new();
    let mut artifacts = BTreeMap::<(ArtifactId, ContentHash), ArtifactRef>::new();
    for revision in revisions {
        for asset in composition_asset_refs(&revision.composition) {
            assets.insert((asset.asset_id.clone(), asset.content_hash.clone()), asset);
        }
        for artifact in &revision.adopted_artifacts {
            artifacts.insert(
                (artifact.artifact_id.clone(), artifact.content_hash.clone()),
                artifact.clone(),
            );
        }
    }
    for draft in drafts {
        for asset in &draft.asset_refs {
            assets.insert(
                (asset.asset_id.clone(), asset.content_hash.clone()),
                asset.clone(),
            );
        }
    }
    for reference in asset_references {
        let asset = AssetRef {
            asset_id: reference.asset_id.clone(),
            content_hash: reference.content_hash.clone(),
        };
        assets.insert((asset.asset_id.clone(), asset.content_hash.clone()), asset);
    }
    let mut hashes = BTreeSet::new();
    for asset in assets.values() {
        hashes.insert(asset.content_hash.clone());
    }
    for artifact in artifacts.values() {
        hashes.insert(artifact.content_hash.clone());
    }
    RequiredContent {
        assets: assets.into_values().collect(),
        artifacts: artifacts.into_values().collect(),
        content_hashes: hashes.into_iter().collect(),
    }
}

fn validate_content_references(
    repositories: &mut dyn Repositories,
    blobs: &dyn BlobStore,
    assets: &[AssetRef],
    artifacts: &[ArtifactRef],
    content_hashes: &[ContentHash],
) -> CoreResult<()> {
    for asset in assets {
        let stored = repositories
            .content()
            .get_asset(&asset.asset_id)?
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::MissingInput,
                    format!("referenced asset {} is missing", asset.asset_id),
                )
                .with_stage("project.backup.content")
            })?;
        if stored.content_hash != asset.content_hash {
            return Err(CoreError::validation(format!(
                "referenced asset {} hash mismatch",
                asset.asset_id
            ))
            .with_stage("project.backup.content"));
        }
    }
    for artifact in artifacts {
        let stored = repositories
            .content()
            .get_artifact(&artifact.artifact_id)?
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::MissingInput,
                    format!("referenced artifact {} is missing", artifact.artifact_id),
                )
                .with_stage("project.backup.content")
            })?;
        if stored.content_hash != artifact.content_hash {
            return Err(CoreError::validation(format!(
                "referenced artifact {} hash mismatch",
                artifact.artifact_id
            ))
            .with_stage("project.backup.content"));
        }
    }
    for content_hash in content_hashes {
        if !blobs.validate(content_hash)? {
            return Err(CoreError::new(
                ErrorCode::BlobCorrupt,
                format!(
                    "required content {} is missing or corrupt in the managed blob store",
                    content_hash.as_str()
                ),
            )
            .with_stage("project.backup.content"));
        }
    }
    Ok(())
}
