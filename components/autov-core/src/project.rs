use crate::commands::apply_composition_commands;
use crate::ids::revision_id_for;
use crate::transaction::within_transaction;
use autov_contracts::canonical::canonical_hash;
use autov_contracts::composition::{Canvas, Color, Composition};
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{ProjectId, RevisionId, WorkspaceId};
use autov_contracts::ports::{StoredIdempotency, UnitOfWork};
use autov_contracts::project::{
    validate_idempotency_key, AdoptPreparedArtifactsRequest, AdoptPreparedArtifactsResult,
    ApplyCommandsRequest, CommandResult, CreateProjectRequest, Project, ProjectCreateResult,
    Revision, VideoGoalSpec,
};
use serde::Serialize;

#[derive(Serialize)]
struct ApplyDigest<'a> {
    project_id: &'a ProjectId,
    actor: &'a str,
    base_revision_id: &'a RevisionId,
    commands: &'a [autov_contracts::project::CompositionCommand],
}

#[derive(Serialize)]
struct AdoptDigest<'a> {
    project_id: &'a ProjectId,
    actor: &'a str,
    base_revision_id: &'a RevisionId,
    artifacts: &'a [autov_contracts::content::ArtifactRef],
    commands: &'a [autov_contracts::project::CompositionCommand],
}

pub fn create_project(
    uow: &mut dyn UnitOfWork,
    request: &CreateProjectRequest,
    now_ms: i64,
) -> CoreResult<ProjectCreateResult> {
    if request.name.trim().is_empty() {
        return Err(CoreError::validation("project name must not be empty"));
    }
    if request.actor.trim().is_empty() {
        return Err(CoreError::validation("project actor must not be empty"));
    }
    request.goal.validate()?;
    let project_id = match &request.project_id {
        Some(id) => id.clone(),
        None => ProjectId::new(format!("project-{now_ms}"))?,
    };
    let revision_id = revision_id_for(&project_id, 1)?;
    let composition = match &request.initial_composition {
        Some(composition) => {
            composition.validate()?;
            composition.clone()
        }
        None => default_composition(&request.goal)?,
    };
    let project = Project {
        project_id: project_id.clone(),
        workspace_id: request.workspace_id.clone(),
        name: request.name.clone(),
        goal: request.goal.clone(),
        head_revision_id: revision_id.clone(),
        head_revision_number: 1,
        aggregate_version: 1,
        created_at_ms: now_ms,
        updated_at_ms: now_ms,
    };
    let initial_revision = Revision {
        revision_id: revision_id.clone(),
        project_id: project_id.clone(),
        revision_number: 1,
        parent_revision_id: None,
        composition,
        adopted_artifacts: Vec::new(),
        command_digest: None,
        idempotency_key: None,
        created_at_ms: now_ms,
        actor: request.actor.clone(),
    };
    within_transaction(uow, |repositories| {
        if repositories.projects().get_project(&project_id)?.is_some() {
            return Err(CoreError::new(
                ErrorCode::AlreadyExists,
                format!("project {project_id} already exists"),
            ));
        }
        repositories.projects().insert_project(&project)?;
        repositories
            .revisions()
            .insert_revision(&initial_revision)?;
        Ok(ProjectCreateResult {
            project,
            initial_revision,
        })
    })
}

pub fn apply_commands(
    uow: &mut dyn UnitOfWork,
    request: &ApplyCommandsRequest,
    now_ms: i64,
) -> CoreResult<CommandResult> {
    request.validate_envelope()?;
    if request.actor.trim().is_empty() {
        return Err(CoreError::validation("command actor must not be empty"));
    }
    let digest = ContentHash::new(canonical_hash(&ApplyDigest {
        project_id: &request.project_id,
        actor: &request.actor,
        base_revision_id: &request.base_revision_id,
        commands: &request.commands,
    })?)?;
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        let existing_idempotency = repositories.idempotency().get(
            &request.project_id,
            &request.actor,
            &request.idempotency_key,
        )?;
        let base_revision = repositories
            .revisions()
            .get_revision(&request.base_revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "base revision {} not found",
                    request.base_revision_id
                ))
            })?;
        if base_revision.project_id != request.project_id {
            return Err(CoreError::validation(
                "base revision belongs to a different project",
            ));
        }

        if let Some(record) = existing_idempotency {
            if record.request_digest != digest {
                return Err(CoreError::idempotency_conflict(
                    "idempotency key was reused with different command parameters",
                ));
            }
            let replay = apply_composition_commands(&base_revision.composition, &request.commands)?;
            let revision = repositories
                .revisions()
                .get_revision(&record.revision_id)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::Internal,
                        "idempotency record references a missing revision",
                    )
                })?;
            return Ok(CommandResult {
                project_id: request.project_id.clone(),
                revision_id: record.revision_id,
                revision_number: revision.revision_number,
                parent_revision_id: request.base_revision_id.clone(),
                command_digest: digest,
                changed_objects: replay.changed_objects,
            });
        }

        if project.head_revision_id != request.base_revision_id {
            return Err(CoreError::revision_conflict(format!(
                "base revision {} is not project head {}",
                request.base_revision_id, project.head_revision_id
            )));
        }

        let applied = apply_composition_commands(&base_revision.composition, &request.commands)?;
        let new_revision_number = base_revision.revision_number.saturating_add(1);
        let new_revision_id = revision_id_for(&request.project_id, new_revision_number)?;
        let new_revision = Revision {
            revision_id: new_revision_id.clone(),
            project_id: request.project_id.clone(),
            revision_number: new_revision_number,
            parent_revision_id: Some(request.base_revision_id.clone()),
            composition: applied.composition,
            adopted_artifacts: base_revision.adopted_artifacts.clone(),
            command_digest: Some(digest.clone()),
            idempotency_key: Some(request.idempotency_key.clone()),
            created_at_ms: now_ms,
            actor: request.actor.clone(),
        };
        repositories.revisions().insert_revision(&new_revision)?;
        let updated = repositories.projects().update_head_cas(
            &request.project_id,
            &request.base_revision_id,
            project.aggregate_version,
            &new_revision_id,
            new_revision_number,
            now_ms,
        )?;
        if !updated {
            return Err(CoreError::revision_conflict(
                "project head changed during command commit",
            ));
        }
        repositories.idempotency().insert(&StoredIdempotency {
            project_id: request.project_id.clone(),
            actor: request.actor.clone(),
            idempotency_key: request.idempotency_key.clone(),
            request_digest: digest.clone(),
            revision_id: new_revision_id.clone(),
            created_at_ms: now_ms,
        })?;
        Ok(CommandResult {
            project_id: request.project_id.clone(),
            revision_id: new_revision_id,
            revision_number: new_revision_number,
            parent_revision_id: request.base_revision_id.clone(),
            command_digest: digest,
            changed_objects: applied.changed_objects,
        })
    })
}

pub fn adopt_prepared_artifacts(
    uow: &mut dyn UnitOfWork,
    request: &AdoptPreparedArtifactsRequest,
    now_ms: i64,
) -> CoreResult<AdoptPreparedArtifactsResult> {
    validate_idempotency_key(&request.idempotency_key)?;
    if request.actor.trim().is_empty() {
        return Err(CoreError::validation("adoption actor must not be empty"));
    }
    if request.artifacts.is_empty() && request.commands.is_empty() {
        return Err(CoreError::validation(
            "adoption must include at least one artifact or command",
        ));
    }
    let digest = ContentHash::new(canonical_hash(&AdoptDigest {
        project_id: &request.project_id,
        actor: &request.actor,
        base_revision_id: &request.base_revision_id,
        artifacts: &request.artifacts,
        commands: &request.commands,
    })?)?;
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        let base_revision = repositories
            .revisions()
            .get_revision(&request.base_revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "base revision {} not found",
                    request.base_revision_id
                ))
            })?;
        if base_revision.project_id != request.project_id {
            return Err(CoreError::validation(
                "base revision belongs to a different project",
            ));
        }
        let applied = apply_composition_commands(&base_revision.composition, &request.commands)?;
        for artifact in &request.artifacts {
            let stored = repositories
                .content()
                .get_artifact(&artifact.artifact_id)?
                .ok_or_else(|| {
                    CoreError::not_found(format!(
                        "prepared artifact {} not found",
                        artifact.artifact_id
                    ))
                })?;
            if stored.content_hash != artifact.content_hash {
                return Err(CoreError::validation(format!(
                    "prepared artifact {} hash mismatch",
                    artifact.artifact_id
                )));
            }
        }

        if let Some(record) = repositories.idempotency().get(
            &request.project_id,
            &request.actor,
            &request.idempotency_key,
        )? {
            if record.request_digest != digest {
                return Err(CoreError::idempotency_conflict(
                    "idempotency key was reused with different adoption parameters",
                ));
            }
            let revision = repositories
                .revisions()
                .get_revision(&record.revision_id)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::Internal,
                        "idempotency record references a missing revision",
                    )
                })?;
            let current = repositories
                .projects()
                .get_project(&request.project_id)?
                .ok_or_else(|| {
                    CoreError::new(ErrorCode::Internal, "project vanished during transaction")
                })?;
            return Ok(AdoptPreparedArtifactsResult {
                project: current,
                revision,
                changed_objects: applied.changed_objects,
            });
        }

        if project.head_revision_id != request.base_revision_id {
            return Err(CoreError::revision_conflict(format!(
                "base revision {} is not project head {}",
                request.base_revision_id, project.head_revision_id
            )));
        }
        let mut adopted_artifacts = base_revision.adopted_artifacts.clone();
        for artifact in &request.artifacts {
            if let Some(existing) = adopted_artifacts
                .iter()
                .find(|existing| existing.artifact_id == artifact.artifact_id)
            {
                if existing.content_hash != artifact.content_hash {
                    return Err(CoreError::validation(
                        "the same artifact id was adopted with a different hash",
                    ));
                }
            } else {
                adopted_artifacts.push(artifact.clone());
            }
        }
        let new_revision_number = base_revision.revision_number.saturating_add(1);
        let new_revision_id = revision_id_for(&request.project_id, new_revision_number)?;
        let new_revision = Revision {
            revision_id: new_revision_id.clone(),
            project_id: request.project_id.clone(),
            revision_number: new_revision_number,
            parent_revision_id: Some(request.base_revision_id.clone()),
            composition: applied.composition,
            adopted_artifacts,
            command_digest: Some(digest.clone()),
            idempotency_key: Some(request.idempotency_key.clone()),
            created_at_ms: now_ms,
            actor: request.actor.clone(),
        };
        repositories.revisions().insert_revision(&new_revision)?;
        let updated = repositories.projects().update_head_cas(
            &request.project_id,
            &request.base_revision_id,
            project.aggregate_version,
            &new_revision_id,
            new_revision_number,
            now_ms,
        )?;
        if !updated {
            return Err(CoreError::revision_conflict(
                "project head changed during adoption commit",
            ));
        }
        repositories.idempotency().insert(&StoredIdempotency {
            project_id: request.project_id.clone(),
            actor: request.actor.clone(),
            idempotency_key: request.idempotency_key.clone(),
            request_digest: digest.clone(),
            revision_id: new_revision_id.clone(),
            created_at_ms: now_ms,
        })?;
        let updated_project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::new(ErrorCode::Internal, "project missing after head update")
            })?;
        Ok(AdoptPreparedArtifactsResult {
            project: updated_project,
            revision: new_revision,
            changed_objects: applied.changed_objects,
        })
    })
}

pub fn get_project(
    uow: &mut dyn UnitOfWork,
    project_id: &ProjectId,
) -> CoreResult<Option<Project>> {
    within_transaction(uow, |repositories| {
        repositories.projects().get_project(project_id)
    })
}

pub fn list_projects(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
) -> CoreResult<Vec<Project>> {
    within_transaction(uow, |repositories| {
        repositories.projects().list_projects(workspace_id)
    })
}

pub fn get_revision(
    uow: &mut dyn UnitOfWork,
    revision_id: &RevisionId,
) -> CoreResult<Option<Revision>> {
    within_transaction(uow, |repositories| {
        repositories.revisions().get_revision(revision_id)
    })
}

fn default_composition(goal: &VideoGoalSpec) -> CoreResult<Composition> {
    let width = goal.target_width.unwrap_or(1920);
    let height = goal.target_height.unwrap_or(1080);
    let canvas = Canvas::new(width, height, Color::opaque(0, 0, 0))?;
    Composition::empty(canvas)
}
