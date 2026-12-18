use crate::draft::summarize_project_drafts;
use crate::transaction::within_transaction;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::ProjectId;
use autov_contracts::ports::UnitOfWork;
use autov_contracts::project_cards::{ListProjectsRequest, ProjectCard, ResumeProjectRequest};
use std::collections::BTreeMap;

pub fn list_project_cards(
    uow: &mut dyn UnitOfWork,
    request: &ListProjectsRequest,
) -> CoreResult<Vec<ProjectCard>> {
    request.validate()?;
    within_transaction(uow, |repositories| {
        let projects = repositories
            .projects()
            .list_projects(&request.workspace_id)?;
        let drafts = repositories
            .projects()
            .list_editing_drafts_for_actor(&request.workspace_id, &request.actor_id)?;
        let draft_summaries =
            summarize_project_drafts(&request.workspace_id, &request.actor_id, drafts)
                .into_iter()
                .map(|summary| (summary.project_id.clone(), summary))
                .collect::<BTreeMap<ProjectId, _>>();
        let resume_positions = repositories
            .projects()
            .list_resume_positions_for_actor(&request.workspace_id, &request.actor_id)?
            .into_iter()
            .map(|position| (position.project_id.clone(), position))
            .collect::<BTreeMap<ProjectId, _>>();
        let mut cards = Vec::new();
        for project in projects {
            if !request.states.is_empty() && !request.states.contains(&project.state) {
                continue;
            }
            let draft_summary = draft_summaries.get(&project.project_id).cloned();
            if request.drafts_only && draft_summary.is_none() {
                continue;
            }
            let resume_position = resume_positions.get(&project.project_id).cloned();
            cards.push(ProjectCard {
                writable: project.state.is_writable(),
                project,
                draft_summary,
                resume_position,
            });
        }
        cards.sort_by(|left, right| {
            right
                .project
                .updated_at_ms
                .cmp(&left.project.updated_at_ms)
                .then_with(|| {
                    left.project
                        .project_id
                        .as_str()
                        .cmp(right.project.project_id.as_str())
                })
        });
        Ok(cards)
    })
}

pub fn resume_project(
    uow: &mut dyn UnitOfWork,
    request: &ResumeProjectRequest,
) -> CoreResult<Option<ProjectCard>> {
    request.validate()?;
    within_transaction(uow, |repositories| {
        let Some(project) = repositories.projects().get_project(&request.project_id)? else {
            return Ok(None);
        };
        if project.workspace_id != request.workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "project resume targets a different workspace",
            ));
        }
        let drafts = repositories.projects().list_editing_drafts(
            &request.workspace_id,
            &request.project_id,
            &request.actor_id,
        )?;
        let draft_summary =
            summarize_project_drafts(&request.workspace_id, &request.actor_id, drafts)
                .into_iter()
                .next();
        let resume_position = repositories.projects().get_resume_position(
            &request.workspace_id,
            &request.project_id,
            &request.actor_id,
        )?;
        Ok(Some(ProjectCard {
            writable: project.state.is_writable(),
            project,
            draft_summary,
            resume_position,
        }))
    })
}
