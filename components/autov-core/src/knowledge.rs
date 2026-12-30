//! Authorized knowledge registration, retrieval and index maintenance.
//!
//! Knowledge rows are content-owned metadata. They never become a second
//! source for project, plan, job or asset facts; the only derived state is the
//! rebuildable search text materialization.

use crate::transaction::within_transaction;
use autov_contracts::content::{
    ContentHash, KnowledgeEntry, KnowledgePack, KnowledgeScope, KnowledgeStatus,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{KnowledgeEntryId, ProjectId, WorkspaceId};
use autov_contracts::ports::UnitOfWork;

pub fn register_knowledge_pack(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    project_id: Option<&ProjectId>,
    pack: &KnowledgePack,
    source_hash: &ContentHash,
    now_ms: i64,
) -> CoreResult<Vec<KnowledgeEntry>> {
    pack.validate()?;
    if now_ms <= 0 {
        return Err(CoreError::validation(
            "knowledge registration timestamp must be positive",
        ));
    }
    within_transaction(uow, |repositories| {
        if let Some(project_id) = project_id {
            let project = repositories
                .projects()
                .get_project(project_id)?
                .ok_or_else(|| {
                    CoreError::not_found(format!("project {project_id} was not found"))
                })?;
            if project.workspace_id != *workspace_id {
                return Err(CoreError::new(
                    ErrorCode::WorkspaceMismatch,
                    "knowledge project belongs to a different workspace",
                ));
            }
            crate::project::ensure_project_writable(&project)?;
        }
        let (scope, project_id) = match project_id {
            Some(project_id) => (KnowledgeScope::Project, Some(project_id.clone())),
            None => (KnowledgeScope::Workspace, None),
        };
        let mut entries = Vec::with_capacity(pack.entries.len());
        for pack_entry in &pack.entries {
            if repositories
                .content()
                .get_knowledge_entry(&pack_entry.knowledge_id)?
                .is_some()
            {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    format!("knowledge entry {} already exists", pack_entry.knowledge_id),
                ));
            }
            let entry = KnowledgeEntry {
                knowledge_id: pack_entry.knowledge_id.clone(),
                kind: pack_entry.kind,
                scope,
                project_id: project_id.clone(),
                source_ref: pack.source_ref.clone(),
                source_hash: source_hash.clone(),
                locator: pack_entry.locator.clone(),
                version: pack_entry.version,
                status: KnowledgeStatus::Reviewed,
                trust_tier: pack_entry.trust_tier,
                applicability: pack_entry.applicability.clone(),
                rights_ref: pack.rights_ref.clone(),
                review_ref: pack_entry.review_ref.clone(),
                title: pack_entry.title.clone(),
                body: pack_entry.body.clone(),
                tags: pack_entry.tags.clone(),
                keywords: pack_entry.keywords.clone(),
                created_at_ms: now_ms,
                updated_at_ms: now_ms,
            };
            entry.validate()?;
            repositories.content().insert_knowledge_entry(&entry)?;
            entries.push(entry);
        }
        Ok(entries)
    })
}

pub fn search_knowledge(
    uow: &mut dyn UnitOfWork,
    project_id: Option<&ProjectId>,
    query: &str,
    reference: Option<&str>,
) -> CoreResult<Vec<KnowledgeEntry>> {
    let query = query.trim();
    let reference = reference.map(str::trim).filter(|value| !value.is_empty());
    if query.is_empty() && reference.is_none() {
        return Err(CoreError::validation(
            "knowledge search requires a query or direct reference",
        ));
    }
    within_transaction(uow, |repositories| {
        repositories.content().search_knowledge_entries(
            project_id,
            (!query.is_empty()).then_some(query),
            reference,
        )
    })
}

pub fn get_knowledge_entry(
    uow: &mut dyn UnitOfWork,
    knowledge_id: &KnowledgeEntryId,
    project_id: Option<&ProjectId>,
) -> CoreResult<Option<KnowledgeEntry>> {
    within_transaction(uow, |repositories| {
        let Some(entry) = repositories.content().get_knowledge_entry(knowledge_id)? else {
            return Ok(None);
        };
        if !entry.visible_to(project_id) {
            return Err(CoreError::authorization_required(
                "knowledge entry is outside the requested workspace/project scope",
            ));
        }
        Ok(Some(entry))
    })
}

pub fn revoke_knowledge_entry(
    uow: &mut dyn UnitOfWork,
    knowledge_id: &KnowledgeEntryId,
    project_id: Option<&ProjectId>,
    now_ms: i64,
) -> CoreResult<KnowledgeEntry> {
    if now_ms <= 0 {
        return Err(CoreError::validation(
            "knowledge revocation timestamp must be positive",
        ));
    }
    within_transaction(uow, |repositories| {
        let mut entry = repositories
            .content()
            .get_knowledge_entry(knowledge_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("knowledge entry {knowledge_id} was not found"))
            })?;
        match entry.scope {
            KnowledgeScope::Workspace if project_id.is_some() => {
                return Err(CoreError::authorization_required(
                    "workspace knowledge must be revoked at workspace scope",
                ))
            }
            KnowledgeScope::Project if entry.project_id.as_ref() != project_id => {
                return Err(CoreError::authorization_required(
                    "knowledge entry is outside the requested project scope",
                ))
            }
            _ => {}
        }
        entry.status = KnowledgeStatus::Revoked;
        entry.updated_at_ms = now_ms.max(entry.created_at_ms);
        entry.validate()?;
        repositories.content().update_knowledge_entry(&entry)?;
        Ok(entry)
    })
}

pub fn rebuild_knowledge_index(uow: &mut dyn UnitOfWork) -> CoreResult<u64> {
    within_transaction(uow, |repositories| {
        let entries = repositories.content().list_all_knowledge_entries()?;
        for entry in &entries {
            repositories.content().update_knowledge_entry(entry)?;
        }
        u64::try_from(entries.len())
            .map_err(|_| CoreError::new(ErrorCode::Internal, "knowledge index size exceeds u64"))
    })
}
