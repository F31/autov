use crate::transaction::within_transaction;
use autov_contracts::composition::{Composition, PlacementMode};
use autov_contracts::editor::{
    EditorSelection, ProjectResumePosition, SaveResumePositionRequest,
    EDITOR_POSITION_SCHEMA_VERSION,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{ProjectId, WorkspaceId};
use autov_contracts::ports::UnitOfWork;

pub fn save_resume_position(
    uow: &mut dyn UnitOfWork,
    request: &SaveResumePositionRequest,
    now_ms: i64,
) -> CoreResult<ProjectResumePosition> {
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
                "editor position project belongs to a different workspace",
            ));
        }
        let revision = repositories
            .revisions()
            .get_revision(&request.revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "editor position revision {} not found",
                    request.revision_id
                ))
            })?;
        if revision.project_id != project.project_id {
            return Err(CoreError::validation(
                "editor position revision belongs to a different project",
            ));
        }
        validate_selection(&revision.composition, &request.selection)?;
        let position = ProjectResumePosition {
            workspace_id: request.workspace_id.clone(),
            project_id: request.project_id.clone(),
            actor_id: request.actor_id.clone(),
            revision_id: request.revision_id.clone(),
            view: request.view,
            selection: request.selection.clone(),
            playhead: request.playhead,
            schema_version: EDITOR_POSITION_SCHEMA_VERSION,
            updated_at_ms: now_ms,
        };
        position.validate()?;
        repositories.projects().upsert_resume_position(&position)?;
        Ok(position)
    })
}

pub fn get_resume_position(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    project_id: &ProjectId,
    actor_id: &str,
) -> CoreResult<Option<ProjectResumePosition>> {
    within_transaction(uow, |repositories| {
        repositories
            .projects()
            .get_resume_position(workspace_id, project_id, actor_id)
    })
}

fn validate_selection(composition: &Composition, selection: &EditorSelection) -> CoreResult<()> {
    match selection {
        EditorSelection::ProjectRoot => Ok(()),
        EditorSelection::Scene { scene_id } => composition
            .scene(scene_id)
            .map(|_| ())
            .ok_or_else(|| target_missing(format!("scene {scene_id} is not in the revision"))),
        EditorSelection::Object {
            scene_id,
            object_id,
        } => {
            let scene = composition.scene(scene_id).ok_or_else(|| {
                target_missing(format!("scene {scene_id} is not in the revision"))
            })?;
            let is_layer = scene
                .layers
                .iter()
                .any(|layer| layer.id.as_str() == object_id);
            let is_component = composition.components.iter().any(|component| {
                component.scene_id == *scene_id
                    && (component.instance_id.as_str() == object_id
                        || component
                            .stable_subobject_ids
                            .iter()
                            .any(|stable_id| stable_id == object_id))
            });
            if is_layer || is_component {
                Ok(())
            } else {
                Err(target_missing(format!(
                    "object {object_id} is not in scene {scene_id}"
                )))
            }
        }
        EditorSelection::Segment { .. } => Ok(()),
        EditorSelection::Clip { track_id, clip_id } => {
            if track_id == &composition.primary_scene_track.id {
                if let Some(clip_id) = clip_id {
                    let found = match &composition.primary_scene_track.placement {
                        PlacementMode::Sequential { .. } => false,
                        PlacementMode::Free {
                            explicit_placements,
                        } => explicit_placements
                            .iter()
                            .any(|placement| placement.track_item_id == *clip_id),
                    };
                    if !found {
                        return Err(target_missing(format!(
                            "clip {clip_id} is not in the primary scene track"
                        )));
                    }
                }
                return Ok(());
            }
            let track = composition
                .tracks
                .iter()
                .find(|track| track.id == *track_id)
                .ok_or_else(|| {
                    target_missing(format!("track {track_id} is not in the revision"))
                })?;
            if let Some(clip_id) = clip_id {
                if !track.items.iter().any(|item| item.id == *clip_id) {
                    return Err(target_missing(format!(
                        "clip {clip_id} is not in track {track_id}"
                    )));
                }
            }
            Ok(())
        }
    }
}

fn target_missing(message: String) -> CoreError {
    CoreError::new(
        ErrorCode::TargetMissing,
        format!("editor position target missing: {message}"),
    )
    .with_stage("editor.position")
}
