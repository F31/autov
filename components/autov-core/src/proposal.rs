use crate::component_packs;
use crate::content_library::ensure_asset_reference_usable;
use crate::content_refs::composition_asset_refs;
use crate::draft::editing_draft_content_digest;
use crate::ids::{proposal_id_for, revision_id_for};
use crate::project::{
    apply_command_batch, ensure_project_writable, record_content_usage,
    resolve_detach_command_context, DetachCommandContext,
};
use crate::transaction::within_transaction;
use autov_contracts::canonical::canonical_hash;
use autov_contracts::composition::{Composition, TrackItemSource};
use autov_contracts::content::ContentHash;
use autov_contracts::draft::DraftTarget;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{
    DraftId, PackId, ProjectId, ProposalId, RevisionId, SceneId, WorkspaceId,
};
use autov_contracts::pack_document::{PackDocumentKind, PackDocumentPin};
use autov_contracts::ports::{BlobStore, Repositories, UnitOfWork};
use autov_contracts::project::{ChangedObject, CompositionCommand, Revision};
use autov_contracts::proposal::{
    AdoptProposalRequest, AdoptProposalResult, DismissProposalRequest, PreviewChangeRequest,
    PreviewChangeResult, ProposalDisposition, ProposalInputDraft, ProposalRecord,
    RecipeProposalProvenance, StoredProposalAdoption,
};
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Serialize)]
struct ProposalCommandDigest<'a> {
    project_id: &'a ProjectId,
    actor_id: &'a str,
    base_revision_id: &'a RevisionId,
    commands: &'a [CompositionCommand],
}

#[derive(Serialize)]
struct AdoptProposalDigest<'a> {
    workspace_id: &'a WorkspaceId,
    project_id: &'a ProjectId,
    actor_id: &'a str,
    proposal_id: &'a ProposalId,
    expected_base_revision_id: &'a RevisionId,
    expected_input_drafts: &'a [ProposalInputDraft],
}

pub fn preview_change(
    uow: &mut dyn UnitOfWork,
    request: &PreviewChangeRequest,
    now_ms: i64,
) -> CoreResult<PreviewChangeResult> {
    preview_change_internal(uow, None, request, None, now_ms)
}

pub fn preview_change_with_blobs(
    uow: &mut dyn UnitOfWork,
    blobs: &dyn BlobStore,
    request: &PreviewChangeRequest,
    now_ms: i64,
) -> CoreResult<PreviewChangeResult> {
    preview_change_internal(uow, Some(blobs), request, None, now_ms)
}

/// Creates a proposal with reviewed recipe provenance recorded on the
/// persisted CreationProposal. It uses the same validation, locking, asset
/// and command pipeline as `preview_change`.
pub fn preview_change_with_recipe(
    uow: &mut dyn UnitOfWork,
    request: &PreviewChangeRequest,
    recipe: RecipeProposalProvenance,
    now_ms: i64,
) -> CoreResult<PreviewChangeResult> {
    recipe.validate()?;
    preview_change_internal(uow, None, request, Some(recipe), now_ms)
}

fn preview_change_internal(
    uow: &mut dyn UnitOfWork,
    blobs: Option<&dyn BlobStore>,
    request: &PreviewChangeRequest,
    recipe: Option<RecipeProposalProvenance>,
    now_ms: i64,
) -> CoreResult<PreviewChangeResult> {
    request.validate()?;
    let targets = normalize_targets(&request.targets);
    let input_draft_ids = normalize_draft_ids(&request.input_drafts);
    let detach_context = if contains_detach(&request.commands) {
        Some(resolve_detach_command_context(
            uow,
            blobs,
            &request.project_id,
            &request.base_revision_id,
            &request.commands,
        )?)
    } else {
        None
    };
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
                "proposal project belongs to a different workspace",
            ));
        }
        ensure_project_writable(&project)?;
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
                "proposal base revision belongs to a different project",
            ));
        }
        if project.head_revision_id != request.base_revision_id {
            return Err(CoreError::revision_conflict(format!(
                "base revision {} is not project head {}; preview against the current head",
                request.base_revision_id, project.head_revision_id
            )));
        }
        validate_targets(&base_revision.composition, &targets)?;
        validate_target_scope(&base_revision.composition, &targets, &request.commands)?;
        let input_drafts = bind_input_drafts(
            repositories,
            &request.workspace_id,
            &request.project_id,
            &request.actor_id,
            &input_draft_ids,
        )?;
        let command_digest = proposal_command_digest(
            &request.project_id,
            &request.actor_id,
            &request.base_revision_id,
            &request.commands,
        )?;
        let (composition, changed_objects, warnings) = preview_apply(
            &base_revision.composition,
            &request.commands,
            detach_context.as_ref(),
        )?;
        component_packs::validate_composition_component_state(repositories, &composition)?;
        for asset in composition_asset_refs(&composition) {
            ensure_asset_reference_usable(repositories, &request.project_id, &asset)?;
        }
        component_packs::validate_component_edit_changes(
            repositories,
            &base_revision.composition,
            &composition,
        )?;
        let affected_scene_ids = affected_scene_ids(&base_revision.composition, &composition);
        let proposal_id = proposal_id_for(
            &request.project_id,
            &request.actor_id,
            &request.base_revision_id,
            command_digest.as_str(),
            now_ms,
        )?;
        let missing_requirements = Vec::new();
        let proposal = ProposalRecord {
            proposal_id: proposal_id.clone(),
            workspace_id: request.workspace_id.clone(),
            project_id: request.project_id.clone(),
            actor_id: request.actor_id.clone(),
            base_revision_id: request.base_revision_id.clone(),
            targets: targets.clone(),
            input_drafts: input_drafts.clone(),
            commands: request.commands.clone(),
            command_digest: command_digest.clone(),
            changed_objects: changed_objects.clone(),
            affected_scene_ids: affected_scene_ids.clone(),
            warnings: warnings.clone(),
            missing_requirements: missing_requirements.clone(),
            disposition: ProposalDisposition::Pending,
            adopted_revision_id: None,
            adopted_unchanged: false,
            consumed_drafts: Vec::new(),
            adopted_changed_objects: Vec::new(),
            created_at_ms: now_ms,
            updated_at_ms: now_ms,
            recipe: recipe.clone(),
        };
        repositories.projects().insert_proposal(&proposal)?;
        Ok(PreviewChangeResult {
            proposal_id,
            targets,
            base_revision_id: request.base_revision_id.clone(),
            command_digest,
            input_drafts,
            changed_objects,
            affected_scene_ids,
            warnings,
            missing_requirements,
            disposition: ProposalDisposition::Pending,
            recipe,
        })
    })
}

pub fn adopt_proposal(
    uow: &mut dyn UnitOfWork,
    request: &AdoptProposalRequest,
    now_ms: i64,
) -> CoreResult<AdoptProposalResult> {
    adopt_proposal_internal(uow, None, request, now_ms)
}

pub fn adopt_proposal_with_blobs(
    uow: &mut dyn UnitOfWork,
    blobs: &dyn BlobStore,
    request: &AdoptProposalRequest,
    now_ms: i64,
) -> CoreResult<AdoptProposalResult> {
    adopt_proposal_internal(uow, Some(blobs), request, now_ms)
}

fn adopt_proposal_internal(
    uow: &mut dyn UnitOfWork,
    blobs: Option<&dyn BlobStore>,
    request: &AdoptProposalRequest,
    now_ms: i64,
) -> CoreResult<AdoptProposalResult> {
    request.validate()?;
    let expected_input_drafts = normalize_input_drafts(&request.expected_input_drafts);
    let request_digest = adopt_request_digest(request, &expected_input_drafts)?;
    let proposal_snapshot = within_transaction(uow, |repositories| {
        repositories.projects().get_proposal(
            &request.workspace_id,
            &request.project_id,
            &request.actor_id,
            &request.proposal_id,
        )
    })?
    .ok_or_else(|| CoreError::not_found(format!("proposal {} not found", request.proposal_id)))?;
    let detach_context = if proposal_snapshot.disposition == ProposalDisposition::Pending
        && contains_detach(&proposal_snapshot.commands)
    {
        Some(resolve_detach_command_context(
            uow,
            blobs,
            &request.project_id,
            &proposal_snapshot.base_revision_id,
            &proposal_snapshot.commands,
        )?)
    } else {
        None
    };
    within_transaction(uow, |repositories| {
        if let Some(adoption) = repositories.projects().get_proposal_adoption(
            &request.workspace_id,
            &request.project_id,
            &request.actor_id,
            &request.idempotency_key,
        )? {
            if adoption.request_digest != request_digest {
                return Err(CoreError::idempotency_conflict(
                    "proposal adoption idempotency key was reused with different parameters",
                ));
            }
            let proposal = repositories
                .projects()
                .get_proposal(
                    &request.workspace_id,
                    &request.project_id,
                    &request.actor_id,
                    &adoption.proposal_id,
                )?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::Internal,
                        "proposal adoption record references a missing proposal",
                    )
                })?;
            return adopted_result(repositories, &proposal);
        }

        let proposal = repositories
            .projects()
            .get_proposal(
                &request.workspace_id,
                &request.project_id,
                &request.actor_id,
                &request.proposal_id,
            )?
            .ok_or_else(|| {
                CoreError::not_found(format!("proposal {} not found", request.proposal_id))
            })?;
        if proposal.disposition == ProposalDisposition::Adopted {
            if proposal.base_revision_id != request.expected_base_revision_id
                || proposal.input_drafts != expected_input_drafts
            {
                return Err(stale_proposal(
                    "the adoption request does not match the already-adopted proposal",
                ));
            }
            repositories
                .projects()
                .insert_proposal_adoption(&StoredProposalAdoption {
                    workspace_id: request.workspace_id.clone(),
                    project_id: request.project_id.clone(),
                    actor_id: request.actor_id.clone(),
                    idempotency_key: request.idempotency_key.clone(),
                    request_digest,
                    proposal_id: proposal.proposal_id.clone(),
                    created_at_ms: now_ms,
                })?;
            return adopted_result(repositories, &proposal);
        }
        if proposal.disposition != ProposalDisposition::Pending {
            return Err(stale_proposal(format!(
                "proposal {} is {} and can no longer be adopted",
                proposal.proposal_id,
                proposal.disposition.as_str()
            )));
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
                "proposal project belongs to a different workspace",
            ));
        }
        ensure_project_writable(&project)?;
        if proposal.base_revision_id != request.expected_base_revision_id
            || proposal.input_drafts != expected_input_drafts
        {
            return Err(stale_proposal(
                "the adoption request does not match the proposal binding",
            ));
        }
        if project.head_revision_id != proposal.base_revision_id {
            return Err(stale_proposal(format!(
                "proposal base revision {} is not project head {}",
                proposal.base_revision_id, project.head_revision_id
            )));
        }
        let base_revision = repositories
            .revisions()
            .get_revision(&proposal.base_revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "proposal base revision {} not found",
                    proposal.base_revision_id
                ))
            })?;
        if base_revision.project_id != proposal.project_id {
            return Err(CoreError::validation(
                "proposal base revision belongs to a different project",
            ));
        }
        validate_targets(&base_revision.composition, &proposal.targets)?;
        validate_target_scope(
            &base_revision.composition,
            &proposal.targets,
            &proposal.commands,
        )?;
        verify_current_input_drafts(repositories, &proposal)?;
        let (composition, changed_objects) = adopt_apply(
            &base_revision.composition,
            &proposal.commands,
            detach_context.as_ref(),
        )?;
        component_packs::validate_composition_component_state(repositories, &composition)?;
        for asset in composition_asset_refs(&composition) {
            ensure_asset_reference_usable(repositories, &proposal.project_id, &asset)?;
        }
        component_packs::validate_component_edit_changes(
            repositories,
            &base_revision.composition,
            &composition,
        )?;
        let pack_document_pins = adopted_pack_document_pins(
            &base_revision.pack_document_pins,
            proposal.recipe.as_ref(),
        )?;
        let unchanged = base_revision.composition == composition;
        let mut adopted_revision = None;
        if !unchanged {
            let revision_number = base_revision.revision_number.saturating_add(1);
            let revision_id = revision_id_for(&proposal.project_id, revision_number)?;
            let revision = Revision {
                revision_id: revision_id.clone(),
                project_id: proposal.project_id.clone(),
                revision_number,
                parent_revision_id: Some(proposal.base_revision_id.clone()),
                composition,
                adopted_artifacts: base_revision.adopted_artifacts.clone(),
                command_digest: Some(proposal.command_digest.clone()),
                idempotency_key: Some(request.idempotency_key.clone()),
                pack_document_pins,
                created_at_ms: now_ms,
                actor: request.actor_id.clone(),
            };
            repositories.revisions().insert_revision(&revision)?;
            record_content_usage(
                repositories,
                &base_revision.composition,
                &revision.composition,
                &proposal.project_id,
                &revision_id,
                now_ms,
            )?;
            let updated = repositories.projects().update_head_cas(
                &proposal.project_id,
                &proposal.base_revision_id,
                project.aggregate_version,
                &revision_id,
                revision_number,
                now_ms,
            )?;
            if !updated {
                return Err(stale_proposal(
                    "project head changed during proposal adoption",
                ));
            }
            adopted_revision = Some(revision);
        }
        for input in &proposal.input_drafts {
            if !repositories
                .projects()
                .delete_editing_draft(&input.draft_id, input.draft_seq)?
            {
                return Err(stale_proposal(format!(
                    "input draft {} changed before adoption",
                    input.draft_id
                )));
            }
        }
        let adopted_changed_objects = if unchanged {
            Vec::new()
        } else {
            changed_objects
        };
        let mut updated_proposal = proposal.clone();
        updated_proposal.disposition = ProposalDisposition::Adopted;
        updated_proposal.adopted_revision_id = adopted_revision
            .as_ref()
            .map(|revision| revision.revision_id.clone());
        updated_proposal.adopted_unchanged = unchanged;
        updated_proposal.consumed_drafts = proposal.input_drafts.clone();
        updated_proposal.adopted_changed_objects = adopted_changed_objects.clone();
        updated_proposal.updated_at_ms = now_ms;
        if !repositories
            .projects()
            .update_proposal(&updated_proposal, ProposalDisposition::Pending)?
        {
            return Err(stale_proposal(
                "proposal disposition changed during adoption",
            ));
        }
        if !updated_proposal.consumed_drafts.is_empty() {
            let pending_proposals = repositories.projects().list_proposals(
                &proposal.workspace_id,
                &proposal.project_id,
                &proposal.actor_id,
                Some(ProposalDisposition::Pending),
            )?;
            for mut other in pending_proposals {
                let references_consumed = other.input_drafts.iter().any(|other_input| {
                    updated_proposal
                        .consumed_drafts
                        .iter()
                        .any(|consumed| consumed.draft_id == other_input.draft_id)
                });
                if references_consumed {
                    other.disposition = ProposalDisposition::Superseded;
                    other.updated_at_ms = now_ms;
                    repositories
                        .projects()
                        .update_proposal(&other, ProposalDisposition::Pending)?;
                }
            }
        }
        repositories
            .projects()
            .insert_proposal_adoption(&StoredProposalAdoption {
                workspace_id: request.workspace_id.clone(),
                project_id: request.project_id.clone(),
                actor_id: request.actor_id.clone(),
                idempotency_key: request.idempotency_key.clone(),
                request_digest,
                proposal_id: proposal.proposal_id.clone(),
                created_at_ms: now_ms,
            })?;
        Ok(AdoptProposalResult {
            proposal: updated_proposal,
            revision: adopted_revision,
            unchanged,
            consumed_drafts: proposal.input_drafts,
            changed_objects: adopted_changed_objects,
        })
    })
}

pub fn dismiss_proposal(
    uow: &mut dyn UnitOfWork,
    request: &DismissProposalRequest,
    now_ms: i64,
) -> CoreResult<ProposalRecord> {
    if request.actor_id.trim().is_empty() {
        return Err(CoreError::validation("proposal actor must not be empty"));
    }
    within_transaction(uow, |repositories| {
        let proposal = repositories
            .projects()
            .get_proposal(
                &request.workspace_id,
                &request.project_id,
                &request.actor_id,
                &request.proposal_id,
            )?
            .ok_or_else(|| {
                CoreError::not_found(format!("proposal {} not found", request.proposal_id))
            })?;
        if proposal.disposition == ProposalDisposition::Dismissed {
            return Ok(proposal);
        }
        if proposal.disposition != ProposalDisposition::Pending {
            return Err(stale_proposal(format!(
                "proposal {} is {} and cannot be dismissed",
                proposal.proposal_id,
                proposal.disposition.as_str()
            )));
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
                "proposal project belongs to a different workspace",
            ));
        }
        ensure_project_writable(&project)?;
        let mut dismissed = proposal;
        dismissed.disposition = ProposalDisposition::Dismissed;
        dismissed.updated_at_ms = now_ms;
        if !repositories
            .projects()
            .update_proposal(&dismissed, ProposalDisposition::Pending)?
        {
            return Err(stale_proposal(
                "proposal disposition changed while dismissing",
            ));
        }
        Ok(dismissed)
    })
}

pub fn get_proposal(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    project_id: &ProjectId,
    actor_id: &str,
    proposal_id: &ProposalId,
) -> CoreResult<Option<ProposalRecord>> {
    within_transaction(uow, |repositories| {
        repositories
            .projects()
            .get_proposal(workspace_id, project_id, actor_id, proposal_id)
    })
}

pub fn list_proposals(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    project_id: &ProjectId,
    actor_id: &str,
    disposition: Option<ProposalDisposition>,
) -> CoreResult<Vec<ProposalRecord>> {
    within_transaction(uow, |repositories| {
        repositories
            .projects()
            .list_proposals(workspace_id, project_id, actor_id, disposition)
    })
}

fn normalize_targets(targets: &[DraftTarget]) -> Vec<DraftTarget> {
    let mut normalized = targets.to_vec();
    normalized.sort_by_key(|target| target.key());
    normalized.dedup_by(|left, right| left.key() == right.key());
    normalized
}

fn normalize_draft_ids(draft_ids: &[DraftId]) -> Vec<DraftId> {
    let mut normalized = draft_ids.to_vec();
    normalized.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    normalized.dedup();
    normalized
}

fn normalize_input_drafts(inputs: &[ProposalInputDraft]) -> Vec<ProposalInputDraft> {
    let mut normalized = inputs.to_vec();
    normalized.sort_by(|left, right| {
        left.draft_id
            .as_str()
            .cmp(right.draft_id.as_str())
            .then(left.draft_seq.cmp(&right.draft_seq))
    });
    normalized
}

fn contains_detach(commands: &[CompositionCommand]) -> bool {
    commands
        .iter()
        .any(|command| matches!(command, CompositionCommand::DetachComponent { .. }))
}

fn proposal_command_digest(
    project_id: &ProjectId,
    actor_id: &str,
    base_revision_id: &RevisionId,
    commands: &[CompositionCommand],
) -> CoreResult<ContentHash> {
    ContentHash::new(canonical_hash(&ProposalCommandDigest {
        project_id,
        actor_id,
        base_revision_id,
        commands,
    })?)
}

fn adopt_request_digest(
    request: &AdoptProposalRequest,
    expected_input_drafts: &[ProposalInputDraft],
) -> CoreResult<ContentHash> {
    ContentHash::new(canonical_hash(&AdoptProposalDigest {
        workspace_id: &request.workspace_id,
        project_id: &request.project_id,
        actor_id: &request.actor_id,
        proposal_id: &request.proposal_id,
        expected_base_revision_id: &request.expected_base_revision_id,
        expected_input_drafts,
    })?)
}

fn bind_input_drafts(
    repositories: &mut dyn Repositories,
    workspace_id: &WorkspaceId,
    project_id: &ProjectId,
    actor_id: &str,
    input_draft_ids: &[DraftId],
) -> CoreResult<Vec<ProposalInputDraft>> {
    let mut inputs = Vec::new();
    for draft_id in input_draft_ids {
        let draft = repositories
            .projects()
            .get_editing_draft_by_id(draft_id)?
            .ok_or_else(|| CoreError::not_found(format!("input draft {draft_id} not found")))?;
        if &draft.workspace_id != workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "input draft belongs to a different workspace",
            ));
        }
        if &draft.project_id != project_id || draft.actor_id != actor_id {
            return Err(CoreError::authorization_required(
                "proposal may only bind its actor's drafts in the same project",
            ));
        }
        inputs.push(ProposalInputDraft {
            draft_id: draft_id.clone(),
            draft_seq: draft.draft_seq,
            content_digest: editing_draft_content_digest(&draft)?,
        });
    }
    Ok(normalize_input_drafts(&inputs))
}

fn verify_current_input_drafts(
    repositories: &mut dyn Repositories,
    proposal: &ProposalRecord,
) -> CoreResult<()> {
    for input in &proposal.input_drafts {
        let draft = repositories
            .projects()
            .get_editing_draft_by_id(&input.draft_id)?
            .ok_or_else(|| {
                stale_proposal(format!(
                    "input draft {} is no longer present",
                    input.draft_id
                ))
            })?;
        if draft.workspace_id != proposal.workspace_id
            || draft.project_id != proposal.project_id
            || draft.actor_id != proposal.actor_id
        {
            return Err(stale_proposal(format!(
                "input draft {} belongs to a different scope",
                input.draft_id
            )));
        }
        if draft.draft_seq != input.draft_seq {
            return Err(stale_proposal(format!(
                "input draft {} sequence changed from {} to {}",
                input.draft_id, input.draft_seq, draft.draft_seq
            )));
        }
        if editing_draft_content_digest(&draft)? != input.content_digest {
            return Err(stale_proposal(format!(
                "input draft {} content changed after preview",
                input.draft_id
            )));
        }
    }
    Ok(())
}

fn validate_targets(composition: &Composition, targets: &[DraftTarget]) -> CoreResult<()> {
    for target in targets {
        match target {
            DraftTarget::ProjectRoot => {}
            DraftTarget::ScriptSegment { .. } => {}
            DraftTarget::Scene { scene_id } => {
                if composition.scene(scene_id).is_none() {
                    return Err(target_missing(format!(
                        "proposal target scene {scene_id} is not in the base revision"
                    )));
                }
            }
            DraftTarget::Instance { instance_id } => {
                if composition.component(instance_id).is_none() {
                    return Err(target_missing(format!(
                        "proposal target component instance {instance_id} is not in the base revision"
                    )));
                }
            }
        }
    }
    Ok(())
}

fn validate_target_scope(
    composition: &Composition,
    targets: &[DraftTarget],
    commands: &[CompositionCommand],
) -> CoreResult<()> {
    if targets
        .iter()
        .any(|target| matches!(target, DraftTarget::ProjectRoot))
    {
        return Ok(());
    }
    let scene_targets = targets
        .iter()
        .filter_map(|target| match target {
            DraftTarget::Scene { scene_id } => Some(scene_id.clone()),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let instance_targets = targets
        .iter()
        .filter_map(|target| match target {
            DraftTarget::Instance { instance_id } => Some(instance_id.clone()),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    for command in commands {
        let allowed = match command {
            CompositionCommand::SetCanvas { .. }
            | CompositionCommand::AddScene { .. }
            | CompositionCommand::SetPrimaryPlacement { .. }
            | CompositionCommand::SetTrackItemTiming { .. }
            | CompositionCommand::SetTrackItemSourceRange { .. }
            | CompositionCommand::SetTrackItemSpeed { .. }
            | CompositionCommand::SetTrackFlags { .. }
            | CompositionCommand::AddTrack { .. }
            | CompositionCommand::RemoveTrack { .. }
            | CompositionCommand::AddTrackItem { .. }
            | CompositionCommand::RemoveTrackItem { .. } => false,
            CompositionCommand::SetCueBinding { binding } => {
                scene_targets.contains(&binding.scene_id)
            }
            CompositionCommand::RemoveCueBinding { binding_id } => composition
                .cue_bindings
                .iter()
                .find(|binding| &binding.binding_id == binding_id)
                .is_some_and(|binding| scene_targets.contains(&binding.scene_id)),
            CompositionCommand::AddOverlay { scene_id, .. } => scene_targets.contains(scene_id),
            CompositionCommand::SetLayerOverlayRole { scene_id, .. } => {
                scene_targets.contains(scene_id)
            }
            CompositionCommand::AddOverlayRect { scene_id, .. } => scene_targets.contains(scene_id),
            CompositionCommand::AddOverlayMagnify { scene_id, .. } => {
                scene_targets.contains(scene_id)
            }
            CompositionCommand::SetOverlayTarget { scene_id, .. } => {
                scene_targets.contains(scene_id)
            }
            CompositionCommand::RemoveScene { scene_id } => scene_targets.contains(scene_id),
            CompositionCommand::SetSceneDuration { scene_id, .. }
            | CompositionCommand::AddLayer { scene_id, .. }
            | CompositionCommand::RemoveLayer { scene_id, .. }
            | CompositionCommand::SetLayerText { scene_id, .. }
            | CompositionCommand::SetLayerTransform { scene_id, .. }
            | CompositionCommand::SetLayerOpacity { scene_id, .. }
            | CompositionCommand::SetLayerAsset { scene_id, .. }
            | CompositionCommand::SetLayerClipRect { scene_id, .. }
            | CompositionCommand::AddAnimation { scene_id, .. }
            | CompositionCommand::RemoveAnimation { scene_id, .. } => {
                scene_targets.contains(scene_id)
            }
            CompositionCommand::AddManualLock { lock }
            | CompositionCommand::RemoveManualLock { lock } => {
                scene_targets.contains(&lock.scene_id)
                    || lock
                        .component_instance_id
                        .as_ref()
                        .is_some_and(|instance_id| instance_targets.contains(instance_id))
            }
            CompositionCommand::InstantiateComponent { instance } => {
                scene_targets.contains(&instance.scene_id)
            }
            CompositionCommand::SetComponentSlot { instance_id, .. }
            | CompositionCommand::SetComponentDataRef { instance_id, .. }
            | CompositionCommand::RemoveComponentInstance { instance_id }
            | CompositionCommand::DetachComponent { instance_id, .. }
            | CompositionCommand::SetComponentOverride { instance_id, .. }
            | CompositionCommand::ClearComponentOverride { instance_id, .. }
            | CompositionCommand::SetComponentStyleOverride { instance_id, .. }
            | CompositionCommand::ClearComponentStyleOverride { instance_id, .. }
            | CompositionCommand::SetComponentAnimationIntent { instance_id, .. }
            | CompositionCommand::ClearComponentAnimationIntent { instance_id, .. } => {
                instance_targets.contains(instance_id)
                    || composition
                        .components
                        .iter()
                        .find(|component| &component.instance_id == instance_id)
                        .is_some_and(|component| scene_targets.contains(&component.scene_id))
            }
        };
        if !allowed {
            return Err(CoreError::validation(
                "a proposal command affects an object outside its bound targets",
            )
            .with_stage("proposal.target.scope")
            .with_details(serde_json::json!({
                "reason": "command_outside_proposal_target",
            })));
        }
    }
    Ok(())
}

fn preview_apply(
    base: &Composition,
    commands: &[CompositionCommand],
    context: Option<&DetachCommandContext>,
) -> CoreResult<(Composition, Vec<ChangedObject>, Vec<String>)> {
    match apply_command_batch(base, commands, context) {
        Ok(applied) => Ok((applied.composition, applied.changed_objects, Vec::new())),
        Err(error) if is_lock_error(&error) => {
            let mut unlocked = base.clone();
            clear_locks(&mut unlocked);
            let applied = apply_command_batch(&unlocked, commands, context)
                .map_err(|fallback_error| map_command_error(fallback_error, "proposal.preview"))?;
            Ok((
                applied.composition,
                applied.changed_objects,
                vec!["target_locked".to_owned()],
            ))
        }
        Err(error) => Err(map_command_error(error, "proposal.preview")),
    }
}

fn adopt_apply(
    base: &Composition,
    commands: &[CompositionCommand],
    context: Option<&DetachCommandContext>,
) -> CoreResult<(Composition, Vec<ChangedObject>)> {
    let applied = apply_command_batch(base, commands, context)
        .map_err(|error| map_command_error(error, "proposal.adopt"))?;
    Ok((applied.composition, applied.changed_objects))
}

fn clear_locks(composition: &mut Composition) {
    composition.manual_locks.clear();
    composition.primary_scene_track.locked = false;
    for track in &mut composition.tracks {
        track.locked = false;
    }
}

fn is_lock_error(error: &CoreError) -> bool {
    if error.code != ErrorCode::ValidationFailed {
        return false;
    }
    if let Some(reason) = error
        .details
        .as_ref()
        .and_then(|details| details.get("reason"))
        .and_then(|reason| reason.as_str())
    {
        if reason.ends_with("_locked") {
            return true;
        }
    }
    let message = error.message.to_ascii_lowercase();
    message.contains("is manually locked") || message.contains("has manual locks")
}

fn map_command_error(mut error: CoreError, stage: &'static str) -> CoreError {
    if error.code == ErrorCode::NotFound {
        error.code = ErrorCode::TargetMissing;
    }
    if is_lock_error(&error) {
        error.code = ErrorCode::TargetLocked;
    }
    error.stage = error.stage.or_else(|| Some(stage.to_owned()));
    error
}

fn affected_scene_ids(base: &Composition, applied: &Composition) -> Vec<SceneId> {
    let mut affected = BTreeSet::new();
    let broad_change = base.canvas != applied.canvas
        || base.primary_scene_track.placement != applied.primary_scene_track.placement
        || base.tracks != applied.tracks;
    if broad_change {
        for scene in base.scenes.iter().chain(applied.scenes.iter()) {
            affected.insert(scene.id.clone());
        }
        for track in base.tracks.iter().chain(applied.tracks.iter()) {
            for item in &track.items {
                if let TrackItemSource::Scene { scene_id } = &item.source {
                    affected.insert(scene_id.clone());
                }
            }
        }
    }
    for scene in &base.scenes {
        if applied.scene(&scene.id) != Some(scene) {
            affected.insert(scene.id.clone());
        }
    }
    for scene in &applied.scenes {
        if base.scene(&scene.id) != Some(scene) {
            affected.insert(scene.id.clone());
        }
    }
    for component in &base.components {
        if !applied.components.contains(component) {
            affected.insert(component.scene_id.clone());
        }
    }
    for component in &applied.components {
        if !base.components.contains(component) {
            affected.insert(component.scene_id.clone());
        }
    }
    for lock in &base.manual_locks {
        if !applied.manual_locks.contains(lock) {
            affected.insert(lock.scene_id.clone());
        }
    }
    for lock in &applied.manual_locks {
        if !base.manual_locks.contains(lock) {
            affected.insert(lock.scene_id.clone());
        }
    }
    affected.into_iter().collect()
}

fn adopted_result(
    repositories: &mut dyn Repositories,
    proposal: &ProposalRecord,
) -> CoreResult<AdoptProposalResult> {
    let revision = match &proposal.adopted_revision_id {
        Some(revision_id) => Some(
            repositories
                .revisions()
                .get_revision(revision_id)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::Internal,
                        "adopted proposal references a missing revision",
                    )
                })?,
        ),
        None => None,
    };
    Ok(AdoptProposalResult {
        proposal: proposal.clone(),
        revision,
        unchanged: proposal.adopted_unchanged,
        consumed_drafts: proposal.consumed_drafts.clone(),
        changed_objects: proposal.adopted_changed_objects.clone(),
    })
}

fn target_missing(message: String) -> CoreError {
    CoreError::new(ErrorCode::TargetMissing, message).with_stage("proposal.target")
}

fn stale_proposal(message: impl Into<String>) -> CoreError {
    CoreError::new(ErrorCode::StaleProposal, message).with_stage("proposal.adopt")
}

fn adopted_pack_document_pins(
    base: &[PackDocumentPin],
    recipe: Option<&RecipeProposalProvenance>,
) -> CoreResult<Vec<PackDocumentPin>> {
    let mut pins = base.to_vec();
    let Some(recipe) = recipe else {
        return Ok(pins);
    };
    recipe.validate()?;
    let pack_id = PackId::new(recipe.recipe_id.clone())?;
    pins.retain(|pin| !(pin.kind == PackDocumentKind::Recipe && pin.pack_id == pack_id));
    pins.push(PackDocumentPin {
        kind: PackDocumentKind::Recipe,
        pack_id,
        version: recipe.recipe_version.clone(),
        content_hash: recipe.recipe_hash.clone(),
    });
    Ok(pins)
}

#[cfg(test)]
mod tests {
    use super::adopted_pack_document_pins;
    use autov_contracts::content::ContentHash;
    use autov_contracts::ids::PackId;
    use autov_contracts::pack_document::{PackDocumentKind, PackDocumentPin};
    use autov_contracts::proposal::RecipeProposalProvenance;

    fn pin(kind: PackDocumentKind, pack_id: &str, version: &str, hash: &[u8]) -> PackDocumentPin {
        PackDocumentPin {
            kind,
            pack_id: PackId::new(pack_id).expect("pack id"),
            version: version.to_owned(),
            content_hash: ContentHash::from_bytes(hash),
        }
    }

    fn recipe() -> RecipeProposalProvenance {
        RecipeProposalProvenance {
            recipe_id: "recipe.training.explainer".to_owned(),
            recipe_version: "1.2.0".to_owned(),
            recipe_hash: ContentHash::from_bytes(b"reviewed recipe"),
        }
    }

    #[test]
    fn adopted_pins_preserve_existing_and_add_recipe_pin() {
        let base = vec![pin(
            PackDocumentKind::Template,
            "pack-template",
            "1.0.0",
            b"template",
        )];
        let recipe = recipe();
        let pins = adopted_pack_document_pins(&base, Some(&recipe)).expect("adopted pins");
        assert_eq!(pins.len(), 2);
        assert_eq!(pins[0], base[0]);
        let recipe_pin = &pins[1];
        assert_eq!(recipe_pin.kind, PackDocumentKind::Recipe);
        assert_eq!(recipe_pin.pack_id.as_str(), "recipe.training.explainer");
        assert_eq!(recipe_pin.version, "1.2.0");
        assert_eq!(recipe_pin.content_hash, recipe.recipe_hash);
    }

    #[test]
    fn adopted_pins_replace_same_recipe_and_keep_other_pins() {
        let base = vec![
            pin(
                PackDocumentKind::Template,
                "pack-template",
                "1.0.0",
                b"template",
            ),
            pin(
                PackDocumentKind::Recipe,
                "recipe.training.explainer",
                "1.0.0",
                b"old recipe",
            ),
            pin(
                PackDocumentKind::Recipe,
                "recipe.other",
                "1.0.0",
                b"other recipe",
            ),
        ];
        let recipe = recipe();
        let pins = adopted_pack_document_pins(&base, Some(&recipe)).expect("adopted pins");
        assert_eq!(pins.len(), 3);
        assert_eq!(
            pins.iter()
                .filter(|pin| pin.kind == PackDocumentKind::Recipe
                    && pin.pack_id.as_str() == "recipe.training.explainer")
                .count(),
            1
        );
        assert!(pins
            .iter()
            .any(|pin| pin.pack_id.as_str() == "recipe.training.explainer"
                && pin.version == "1.2.0"
                && pin.content_hash == recipe.recipe_hash));
        assert!(pins
            .iter()
            .any(|pin| pin.pack_id.as_str() == "recipe.other"));
        assert!(pins
            .iter()
            .any(|pin| pin.kind == PackDocumentKind::Template));
    }

    #[test]
    fn adopted_pins_keep_base_pins_without_recipe() {
        let base = vec![pin(
            PackDocumentKind::ScenarioKit,
            "pack-kit",
            "1.0.0",
            b"kit",
        )];
        assert_eq!(
            adopted_pack_document_pins(&base, None).expect("adopted pins"),
            base
        );
    }
}
