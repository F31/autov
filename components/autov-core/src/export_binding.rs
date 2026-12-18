use crate::ids::short_hash;
use crate::transaction::within_transaction;
use autov_contracts::composition::{Composition, DurationSpec};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::export_binding::{
    ConfirmExportRequest, ExportBinding, ExportDraftItem, PrepareExportRequest, PreparedExport,
};
use autov_contracts::ports::UnitOfWork;

pub fn prepare_export(
    uow: &mut dyn UnitOfWork,
    request: &PrepareExportRequest,
    now_ms: i64,
) -> CoreResult<PreparedExport> {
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
                "export preparation targets a different workspace",
            ));
        }
        let revision = repositories
            .revisions()
            .get_revision(&project.head_revision_id)?
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::MissingInput,
                    format!(
                        "project head revision {} is missing",
                        project.head_revision_id
                    ),
                )
                .with_stage("export.prepare")
            })?;
        if revision.project_id != project.project_id {
            return Err(CoreError::validation(
                "project head revision belongs to a different project",
            ));
        }
        let (scene_count, duration_ms) = composition_summary(&revision.composition);
        let drafts = repositories
            .projects()
            .list_editing_drafts(
                &request.workspace_id,
                &request.project_id,
                &request.actor_id,
            )?
            .into_iter()
            .map(|draft| ExportDraftItem {
                stale: draft.base_revision_id != project.head_revision_id,
                draft_id: draft.draft_id,
                kind: draft.kind,
                target: draft.target,
                draft_seq: draft.draft_seq,
                base_revision_id: draft.base_revision_id,
                updated_at_ms: draft.updated_at_ms,
            })
            .collect::<Vec<_>>();
        let draft_count = drafts.len() as u32;
        Ok(PreparedExport {
            workspace_id: request.workspace_id.clone(),
            project_id: request.project_id.clone(),
            actor_id: request.actor_id.clone(),
            head_revision_id: project.head_revision_id.clone(),
            head_revision_number: project.head_revision_number,
            scene_count,
            duration_ms,
            draft_count,
            requires_draft_confirmation: draft_count > 0,
            drafts,
            empty: scene_count == 0 || duration_ms == 0,
            prepared_at_ms: now_ms,
        })
    })
}

pub fn confirm_export(
    uow: &mut dyn UnitOfWork,
    request: &ConfirmExportRequest,
    now_ms: i64,
) -> CoreResult<ExportBinding> {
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
                "export confirmation targets a different workspace",
            ));
        }
        let revision = repositories
            .revisions()
            .get_revision(&request.revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("revision {} not found", request.revision_id))
            })?;
        if revision.project_id != project.project_id {
            return Err(CoreError::validation(
                "export revision belongs to a different project",
            ));
        }
        let expected_head = repositories
            .revisions()
            .get_revision(&request.expected_head_revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "expected head revision {} not found",
                    request.expected_head_revision_id
                ))
            })?;
        if expected_head.project_id != project.project_id {
            return Err(CoreError::validation(
                "expected export head belongs to a different project",
            ));
        }
        if project.head_revision_id != request.expected_head_revision_id
            && revision.revision_number >= expected_head.revision_number
        {
            return Err(CoreError::revision_conflict(format!(
                "project head moved from {} to {}; reselect the export version",
                request.expected_head_revision_id, project.head_revision_id
            ))
            .with_details(serde_json::json!({
                "reason": "export_head_changed",
                "expected_head_revision_id": request.expected_head_revision_id.as_str(),
                "current_head_revision_id": project.head_revision_id.as_str(),
                "selected_revision_id": request.revision_id.as_str(),
            }))
            .with_stage("export.confirm"));
        }
        revision.composition.validate()?;
        let (scene_count, duration_ms) = composition_summary(&revision.composition);
        if scene_count == 0 || duration_ms == 0 {
            return Err(
                CoreError::validation("project has no adopted scene content to export")
                    .with_details(serde_json::json!({
                        "reason": "empty_project",
                        "revision_id": revision.revision_id.as_str(),
                    }))
                    .with_stage("export.confirm"),
            );
        }
        let drafts = repositories.projects().list_editing_drafts(
            &request.workspace_id,
            &request.project_id,
            &request.actor_id,
        )?;
        let ignored_draft_ids = drafts
            .into_iter()
            .map(|draft| draft.draft_id)
            .collect::<Vec<_>>();
        let draft_count = ignored_draft_ids.len() as u32;
        if draft_count > 0 && !request.continue_with_drafts {
            return Err(CoreError::validation(
                "unadopted drafts exist; confirm continuing with the adopted revision",
            )
            .with_details(serde_json::json!({
                "reason": "unadopted_drafts",
                "draft_count": draft_count,
                "revision_id": revision.revision_id.as_str(),
            }))
            .with_stage("export.confirm"));
        }
        let timestamp = now_ms.to_string();
        let binding_id = format!(
            "export-binding-{}",
            short_hash(
                &[
                    request.workspace_id.as_str(),
                    request.project_id.as_str(),
                    request.actor_id.as_str(),
                    request.revision_id.as_str(),
                    request.expected_head_revision_id.as_str(),
                    timestamp.as_str(),
                ],
                24
            )
        );
        Ok(ExportBinding {
            binding_id,
            workspace_id: request.workspace_id.clone(),
            project_id: request.project_id.clone(),
            actor_id: request.actor_id.clone(),
            revision_id: revision.revision_id,
            revision_number: revision.revision_number,
            head_revision_id: project.head_revision_id,
            drafts_acknowledged: draft_count > 0,
            ignored_draft_ids,
            created_at_ms: now_ms,
        })
    })
}

fn composition_summary(composition: &Composition) -> (u32, u64) {
    let scene_count = composition.scenes.len() as u32;
    let duration_ms = composition
        .scenes
        .iter()
        .map(|scene| match &scene.duration {
            DurationSpec::Fixed { duration } => duration.seconds_f64().max(0.0) * 1000.0,
            DurationSpec::Auto { min, max } => min
                .as_ref()
                .or(max.as_ref())
                .map(|duration| duration.seconds_f64().max(0.0) * 1000.0)
                .unwrap_or(0.0),
        })
        .sum::<f64>()
        .round();
    let duration_ms = if duration_ms.is_finite() && duration_ms > 0.0 {
        duration_ms.min(u64::MAX as f64) as u64
    } else {
        0
    };
    (scene_count, duration_ms)
}
