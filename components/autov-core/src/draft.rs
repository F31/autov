use crate::ids::draft_id_for;
use crate::project::ensure_project_writable;
use crate::transaction::within_transaction;
use autov_contracts::canonical::canonical_hash;
use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::draft::{
    DraftKind, DraftSaveReceipt, DraftTarget, EditingDraft, ProjectDraftSummary, SaveDraftRequest,
    StoredDraftRequest, DRAFT_SCHEMA_VERSION,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{ProjectId, RevisionId, WorkspaceId};
use autov_contracts::ports::{Repositories, UnitOfWork};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
struct DraftContentDigest<'a> {
    schema_version: u32,
    kind: DraftKind,
    target: &'a DraftTarget,
    base_revision_id: &'a RevisionId,
    payload: &'a serde_json::Value,
    asset_refs: &'a [AssetRef],
}

#[derive(Serialize)]
struct SaveDraftDigest<'a> {
    workspace_id: &'a WorkspaceId,
    project_id: &'a ProjectId,
    actor_id: &'a str,
    kind: DraftKind,
    target: &'a DraftTarget,
    base_revision_id: &'a RevisionId,
    expected_seq: u64,
    schema_version: u32,
    payload: &'a serde_json::Value,
    asset_refs: &'a [AssetRef],
}

pub fn save_draft(
    uow: &mut dyn UnitOfWork,
    request: &SaveDraftRequest,
    now_ms: i64,
) -> CoreResult<DraftSaveReceipt> {
    request.validate()?;
    let request_digest = request_digest(request)?;
    within_transaction(uow, |repositories| {
        if let Some(stored) = repositories.projects().get_draft_request(
            &request.workspace_id,
            &request.project_id,
            &request.actor_id,
            &request.request_key,
        )? {
            if stored.request_digest != request_digest {
                return Err(CoreError::idempotency_conflict(
                    "draft save request key was reused with different parameters",
                ));
            }
            return Ok(receipt_from_stored(request, &stored));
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
                "draft project belongs to a different workspace",
            ));
        }
        ensure_project_writable(&project)?;
        let base_revision = repositories
            .revisions()
            .get_revision(&request.base_revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "draft base revision {} not found",
                    request.base_revision_id
                ))
            })?;
        if base_revision.project_id != project.project_id {
            return Err(CoreError::validation(
                "draft base revision belongs to a different project",
            ));
        }
        validate_target(&base_revision.composition, &request.target)?;
        validate_draft_asset_refs(repositories, &request.project_id, &request.asset_refs)?;

        let target_key = request.target.key();
        let existing = repositories.projects().get_editing_draft(
            &request.workspace_id,
            &request.project_id,
            &request.actor_id,
            request.kind,
            &target_key,
        )?;
        let (draft_id, new_seq) = match &existing {
            Some(draft) if request.expected_seq == 0 => {
                return Err(draft_conflict(
                    &request.project_id,
                    "draft already exists at this target; use expected_seq to update it",
                ));
            }
            Some(draft) if draft.draft_seq != request.expected_seq => {
                return Err(draft_conflict(
                    &request.project_id,
                    "draft sequence does not match expected_seq",
                ));
            }
            Some(draft) => {
                let next = request.expected_seq.checked_add(1).ok_or_else(|| {
                    CoreError::validation("draft sequence overflow").with_stage("draft.save")
                })?;
                (draft.draft_id.clone(), next)
            }
            None if request.expected_seq == 0 => (
                draft_id_for(
                    request.workspace_id.as_str(),
                    &request.project_id,
                    &request.actor_id,
                    &request.request_key,
                    now_ms,
                )?,
                1,
            ),
            None => {
                return Err(draft_conflict(
                    &request.project_id,
                    "draft does not exist; expected_seq 0 is required for a new draft",
                ));
            }
        };
        let content_digest = draft_content_digest(
            request.kind,
            &request.target,
            &request.base_revision_id,
            &request.payload,
            &request.asset_refs,
        )?;
        let draft = EditingDraft {
            draft_id,
            workspace_id: request.workspace_id.clone(),
            project_id: request.project_id.clone(),
            actor_id: request.actor_id.clone(),
            kind: request.kind,
            target: request.target.clone(),
            base_revision_id: request.base_revision_id.clone(),
            draft_seq: new_seq,
            schema_version: DRAFT_SCHEMA_VERSION,
            payload: request.payload.clone(),
            asset_refs: request.asset_refs.clone(),
            updated_at_ms: now_ms,
        };
        draft.validate()?;
        match &existing {
            Some(_) => {
                let updated = repositories
                    .projects()
                    .update_editing_draft(&draft, request.expected_seq)?;
                if !updated {
                    return Err(draft_conflict(
                        &request.project_id,
                        "draft changed during the save",
                    ));
                }
            }
            None => {
                if let Err(error) = repositories.projects().insert_editing_draft(&draft) {
                    if error.code == ErrorCode::AlreadyExists {
                        return Err(draft_conflict(
                            &request.project_id,
                            "draft was created concurrently",
                        ));
                    }
                    return Err(error);
                }
            }
        }

        let stale = project.head_revision_id != request.base_revision_id;
        let receipt = DraftSaveReceipt {
            draft_id: draft.draft_id.clone(),
            workspace_id: request.workspace_id.clone(),
            project_id: request.project_id.clone(),
            actor_id: request.actor_id.clone(),
            kind: request.kind,
            target: request.target.clone(),
            base_revision_id: request.base_revision_id.clone(),
            draft_seq: draft.draft_seq,
            schema_version: DRAFT_SCHEMA_VERSION,
            saved_at_ms: now_ms,
            stale,
            content_digest,
        };
        let stored = StoredDraftRequest {
            workspace_id: request.workspace_id.clone(),
            project_id: request.project_id.clone(),
            actor_id: request.actor_id.clone(),
            request_key: request.request_key.clone(),
            request_digest,
            draft_id: receipt.draft_id.clone(),
            draft_seq: receipt.draft_seq,
            schema_version: receipt.schema_version,
            saved_at_ms: receipt.saved_at_ms,
            stale: receipt.stale,
            content_digest: receipt.content_digest.clone(),
        };
        repositories.projects().insert_draft_request(&stored)?;
        Ok(receipt)
    })
}

pub fn get_editing_draft(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    project_id: &ProjectId,
    actor_id: &str,
    kind: DraftKind,
    target: &DraftTarget,
) -> CoreResult<Option<EditingDraft>> {
    within_transaction(uow, |repositories| {
        repositories.projects().get_editing_draft(
            workspace_id,
            project_id,
            actor_id,
            kind,
            &target.key(),
        )
    })
}

pub fn list_editing_drafts(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    project_id: &ProjectId,
    actor_id: &str,
) -> CoreResult<Vec<EditingDraft>> {
    within_transaction(uow, |repositories| {
        repositories
            .projects()
            .list_editing_drafts(workspace_id, project_id, actor_id)
    })
}

/// Returns per-project draft counts and the latest draft target for the
/// "has drafts" filter and project-card resume hint.
pub fn list_project_draft_summaries(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    actor_id: &str,
) -> CoreResult<Vec<ProjectDraftSummary>> {
    within_transaction(uow, |repositories| {
        let drafts = repositories
            .projects()
            .list_editing_drafts_for_actor(workspace_id, actor_id)?;
        Ok(summarize_project_drafts(workspace_id, actor_id, drafts))
    })
}

pub(crate) fn summarize_project_drafts(
    workspace_id: &WorkspaceId,
    actor_id: &str,
    drafts: Vec<EditingDraft>,
) -> Vec<ProjectDraftSummary> {
    let mut summaries = BTreeMap::<ProjectId, ProjectDraftSummary>::new();
    for draft in drafts {
        match summaries.get_mut(&draft.project_id) {
            Some(summary) => {
                summary.draft_count = summary.draft_count.saturating_add(1);
                if draft.updated_at_ms > summary.latest_updated_at_ms
                    || (draft.updated_at_ms == summary.latest_updated_at_ms
                        && draft.draft_id > summary.latest_draft_id)
                {
                    summary.latest_draft_id = draft.draft_id;
                    summary.latest_kind = draft.kind;
                    summary.latest_target = draft.target;
                    summary.latest_base_revision_id = draft.base_revision_id;
                    summary.latest_updated_at_ms = draft.updated_at_ms;
                }
            }
            None => {
                summaries.insert(
                    draft.project_id.clone(),
                    ProjectDraftSummary {
                        workspace_id: workspace_id.clone(),
                        project_id: draft.project_id.clone(),
                        actor_id: actor_id.to_owned(),
                        draft_count: 1,
                        latest_draft_id: draft.draft_id,
                        latest_kind: draft.kind,
                        latest_target: draft.target,
                        latest_base_revision_id: draft.base_revision_id,
                        latest_updated_at_ms: draft.updated_at_ms,
                    },
                );
            }
        }
    }
    summaries.into_values().collect()
}

fn request_digest(request: &SaveDraftRequest) -> CoreResult<ContentHash> {
    ContentHash::new(canonical_hash(&SaveDraftDigest {
        workspace_id: &request.workspace_id,
        project_id: &request.project_id,
        actor_id: &request.actor_id,
        kind: request.kind,
        target: &request.target,
        base_revision_id: &request.base_revision_id,
        expected_seq: request.expected_seq,
        schema_version: DRAFT_SCHEMA_VERSION,
        payload: &request.payload,
        asset_refs: &request.asset_refs,
    })?)
}

fn draft_content_digest(
    kind: DraftKind,
    target: &DraftTarget,
    base_revision_id: &RevisionId,
    payload: &serde_json::Value,
    asset_refs: &[AssetRef],
) -> CoreResult<ContentHash> {
    ContentHash::new(canonical_hash(&DraftContentDigest {
        schema_version: DRAFT_SCHEMA_VERSION,
        kind,
        target,
        base_revision_id,
        payload,
        asset_refs,
    })?)
}

pub fn editing_draft_content_digest(draft: &EditingDraft) -> CoreResult<ContentHash> {
    draft_content_digest(
        draft.kind,
        &draft.target,
        &draft.base_revision_id,
        &draft.payload,
        &draft.asset_refs,
    )
}

fn receipt_from_stored(
    request: &SaveDraftRequest,
    stored: &StoredDraftRequest,
) -> DraftSaveReceipt {
    DraftSaveReceipt {
        draft_id: stored.draft_id.clone(),
        workspace_id: request.workspace_id.clone(),
        project_id: request.project_id.clone(),
        actor_id: request.actor_id.clone(),
        kind: request.kind,
        target: request.target.clone(),
        base_revision_id: request.base_revision_id.clone(),
        draft_seq: stored.draft_seq,
        schema_version: stored.schema_version,
        saved_at_ms: stored.saved_at_ms,
        stale: stored.stale,
        content_digest: stored.content_digest.clone(),
    }
}

fn validate_target(
    composition: &autov_contracts::composition::Composition,
    target: &DraftTarget,
) -> CoreResult<()> {
    match target {
        DraftTarget::ProjectRoot => Ok(()),
        DraftTarget::ScriptSegment { .. } => Ok(()),
        DraftTarget::Scene { scene_id } => {
            composition.scene(scene_id).map(|_| ()).ok_or_else(|| {
                CoreError::new(
                    ErrorCode::TargetMissing,
                    format!("draft target scene {scene_id} is not in the base revision"),
                )
                .with_stage("draft.target")
            })
        }
        DraftTarget::Instance { instance_id } => composition
            .component(instance_id)
            .map(|_| ())
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::TargetMissing,
                    format!(
                        "draft target component instance {instance_id} is not in the base revision"
                    ),
                )
                .with_stage("draft.target")
            }),
    }
}

fn validate_draft_asset_refs(
    repositories: &mut dyn Repositories,
    project_id: &ProjectId,
    asset_refs: &[AssetRef],
) -> CoreResult<()> {
    for asset in asset_refs {
        let stored = repositories
            .content()
            .get_asset(&asset.asset_id)?
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::MissingInput,
                    format!("draft references missing asset {}", asset.asset_id),
                )
                .with_stage("draft.assets")
            })?;
        if stored.content_hash != asset.content_hash {
            return Err(CoreError::validation(format!(
                "draft references asset {} with a mismatched hash",
                asset.asset_id
            ))
            .with_stage("draft.assets"));
        }
        crate::content_library::ensure_asset_reference_usable(repositories, project_id, asset)?;
    }
    Ok(())
}

fn draft_conflict(project_id: &ProjectId, message: &str) -> CoreError {
    CoreError::new(
        ErrorCode::DraftConflict,
        format!("draft conflict for project {project_id}: {message}"),
    )
    .with_stage("draft.save")
}
