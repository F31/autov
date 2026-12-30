use crate::transaction::within_transaction;
use autov_contracts::content::{ContentHash, KnowledgeScope, KnowledgeStatus};
use autov_contracts::context_builder::{
    build_context_bundle, BuildContextBundleRequest, ContextAuthority, ContextBundle,
    ContextCandidate, ContextSourceRef,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::pack_document::PackDocumentKind;
use autov_contracts::pack_lifecycle::CapabilityPackLifecycleState;
use autov_contracts::ports::UnitOfWork;

pub fn build_context_bundle_from_revision(
    uow: &mut dyn UnitOfWork,
    request: &BuildContextBundleRequest,
) -> CoreResult<ContextBundle> {
    request.validate()?;
    if request.candidates.iter().any(|candidate| {
        candidate.item_id == "current-goal" || candidate.item_id == "current-revision"
    }) {
        return Err(CoreError::validation(
            "context candidates must not shadow current goal/revision items",
        ));
    }
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "context project {} was not found",
                    request.project_id
                ))
            })?;
        if project.head_revision_id != request.revision_id {
            return Err(CoreError::validation(
                "context revision must be the current project head revision",
            ));
        }
        let revision = repositories
            .revisions()
            .get_revision(&request.revision_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "context revision {} was not found",
                    request.revision_id
                ))
            })?;
        if revision.project_id != request.project_id {
            return Err(CoreError::validation(
                "context revision does not belong to the requested project",
            ));
        }
        let goal_content = serde_json::to_string(&project.goal).map_err(|error| {
            CoreError::validation(format!("current goal could not be encoded: {error}"))
        })?;
        let revision_content = serde_json::to_string(&revision.composition).map_err(|error| {
            CoreError::validation(format!(
                "current revision composition could not be encoded: {error}"
            ))
        })?;
        let mut candidates = vec![
            current_candidate(
                "current-goal",
                ContextAuthority::Goal,
                &request.project_id,
                project.project_id.as_str(),
                format!("revision-{}", revision.revision_number),
                "current project goal",
                &goal_content,
            ),
            current_candidate(
                "current-revision",
                ContextAuthority::Revision,
                &request.project_id,
                revision.revision_id.as_str(),
                format!("revision-{}", revision.revision_number),
                "current head composition revision",
                &revision_content,
            ),
        ];
        let query = request
            .query
            .as_deref()
            .map(str::trim)
            .filter(|query| !query.is_empty())
            .map(str::to_lowercase);
        for entry in repositories.content().list_all_knowledge_entries()? {
            if entry.status != KnowledgeStatus::Reviewed {
                continue;
            }
            let authorized = match entry.scope {
                KnowledgeScope::Workspace => true,
                KnowledgeScope::Project => entry.project_id.as_ref() == Some(&request.project_id),
            };
            if !authorized {
                continue;
            }
            if let Some(query) = &query {
                let haystack = format!(
                    "{}\n{}\n{}\n{}",
                    entry.title,
                    entry.body,
                    entry.tags.join(" "),
                    entry.keywords.join(" ")
                )
                .to_lowercase();
                if !haystack.contains(query) {
                    continue;
                }
            }
            let item_id = format!("repo-knowledge-{}", entry.knowledge_id.as_str());
            if request
                .candidates
                .iter()
                .any(|candidate| candidate.item_id == item_id)
            {
                return Err(CoreError::validation(
                    "context candidates must not shadow repository knowledge items",
                ));
            }
            let content = format!("{}\n{}", entry.title, entry.body);
            let token_count = estimate_tokens(&content);
            candidates.push(ContextCandidate {
                item_id,
                source: ContextSourceRef {
                    source_kind: ContextAuthority::Knowledge,
                    trust_tier: Some(entry.trust_tier),
                    source_id: entry.knowledge_id.as_str().to_owned(),
                    version: format!("v{}", entry.version),
                    reason: format!(
                        "reviewed {} knowledge",
                        match entry.scope {
                            KnowledgeScope::Workspace => "workspace",
                            KnowledgeScope::Project => "project",
                        }
                    ),
                    content_hash: ContentHash::from_bytes(content.as_bytes()),
                    project_id: Some(request.project_id.clone()),
                },
                content,
                token_count,
                hard_constraint: false,
                authorized: true,
                priority: 20,
            });
        }
        for skill in repositories.content().list_host_skills()? {
            if skill.state != CapabilityPackLifecycleState::Enabled {
                continue;
            }
            let item_id = format!("repo-skill-{}@{}", skill.skill_id, skill.version);
            if request
                .candidates
                .iter()
                .any(|candidate| candidate.item_id == item_id)
            {
                return Err(CoreError::validation(
                    "context candidates must not shadow repository skill items",
                ));
            }
            let content = format!(
                "enabled host skill {}@{} content_hash={}",
                skill.skill_id,
                skill.version,
                skill.content_hash.as_str()
            );
            candidates.push(ContextCandidate {
                item_id,
                source: ContextSourceRef {
                    source_kind: ContextAuthority::PlaybookSkill,
                    trust_tier: None,
                    source_id: skill.skill_id,
                    version: skill.version,
                    reason: "enabled host skill".to_owned(),
                    content_hash: skill.content_hash,
                    project_id: Some(request.project_id.clone()),
                },
                token_count: estimate_tokens(&content),
                content,
                hard_constraint: false,
                authorized: true,
                priority: 25,
            });
        }
        for document in repositories
            .content()
            .list_pack_documents(PackDocumentKind::ScenarioKit)?
        {
            let item_id = format!(
                "repo-scenario-kit-{}@{}",
                document.pack_id, document.version
            );
            if request
                .candidates
                .iter()
                .any(|candidate| candidate.item_id == item_id)
            {
                return Err(CoreError::validation(
                    "context candidates must not shadow repository scenario kit items",
                ));
            }
            let content = document.manifest_json;
            candidates.push(ContextCandidate {
                item_id,
                source: ContextSourceRef {
                    source_kind: ContextAuthority::ScenarioKit,
                    trust_tier: None,
                    source_id: document.pack_id.as_str().to_owned(),
                    version: document.version,
                    reason: "registered scenario kit".to_owned(),
                    content_hash: document.content_hash,
                    project_id: Some(request.project_id.clone()),
                },
                token_count: estimate_tokens(&content),
                content,
                hard_constraint: false,
                authorized: true,
                priority: 30,
            });
        }
        if let Some(actor_id) = request.actor_id.as_deref() {
            let settings = repositories
                .settings()
                .get_workspace_settings()?
                .unwrap_or_default();
            for preference in &settings.preferences {
                if !preference.enabled || preference.actor_id != actor_id {
                    continue;
                }
                let item_id = format!("repo-preference-{}", preference.preference_id);
                if request
                    .candidates
                    .iter()
                    .any(|candidate| candidate.item_id == item_id)
                {
                    return Err(CoreError::validation(
                        "context candidates must not shadow repository preference items",
                    ));
                }
                let content = format!("{}: {}", preference.key, preference.value);
                candidates.push(ContextCandidate {
                    item_id,
                    source: ContextSourceRef {
                        source_kind: ContextAuthority::ExplicitPreference,
                        trust_tier: None,
                        source_id: preference.preference_id.clone(),
                        version: format!("updated-{}", preference.updated_at_ms),
                        reason: format!("explicit preference from actor {actor_id}"),
                        content_hash: ContentHash::from_bytes(content.as_bytes()),
                        project_id: Some(request.project_id.clone()),
                    },
                    token_count: estimate_tokens(&content),
                    content,
                    hard_constraint: false,
                    authorized: true,
                    priority: 22,
                });
            }
        }
        if let Some(snapshot) = repositories.capabilities().latest_capability_snapshot()? {
            if request
                .candidates
                .iter()
                .any(|candidate| candidate.item_id == "repo-capability-summary")
            {
                return Err(CoreError::validation(
                    "context candidates must not shadow repository capability summary",
                ));
            }
            let content = serde_json::to_string(&snapshot).map_err(|error| {
                CoreError::validation(format!("capability summary could not be encoded: {error}"))
            })?;
            let snapshot_hash = snapshot.snapshot_hash()?;
            candidates.push(ContextCandidate {
                item_id: "repo-capability-summary".to_owned(),
                source: ContextSourceRef {
                    source_kind: ContextAuthority::CapabilitySummary,
                    trust_tier: None,
                    source_id: "capability-registry".to_owned(),
                    version: snapshot_hash.as_str().to_owned(),
                    reason: "latest capability registry snapshot".to_owned(),
                    content_hash: snapshot_hash,
                    project_id: Some(request.project_id.clone()),
                },
                token_count: estimate_tokens(&content),
                content,
                hard_constraint: false,
                authorized: true,
                priority: 15,
            });
        }
        let schema_snapshot = repositories.capabilities().latest_capability_snapshot()?;
        for capability in &request.tool_schema_candidates {
            let item_id = format!("repo-tool-schema-{}", capability.as_str());
            if candidates
                .iter()
                .any(|candidate| candidate.item_id == item_id)
                || request
                    .candidates
                    .iter()
                    .any(|candidate| candidate.item_id == item_id)
            {
                return Err(CoreError::validation(
                    "context tool schema candidates must be unique and unshadowed",
                ));
            }
            let snapshot = schema_snapshot.as_ref().ok_or_else(|| {
                CoreError::new(
                    ErrorCode::UnsupportedCapability,
                    format!(
                        "tool schema candidate {} has no capability registry snapshot",
                        capability.as_str()
                    ),
                )
            })?;
            let entry = snapshot
                .entries
                .iter()
                .find(|entry| {
                    entry.capability_id == *capability
                        && entry.health == autov_contracts::capability::CapabilityHealth::Available
                })
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::UnsupportedCapability,
                        format!(
                            "tool schema candidate {} is not available in the latest registry",
                            capability.as_str()
                        ),
                    )
                })?;
            let schema = autov_contracts::capability_schema::capability_input_schema(*capability)?;
            let content = serde_json::to_string(&schema).map_err(|error| {
                CoreError::validation(format!("tool input schema could not be encoded: {error}"))
            })?;
            candidates.push(ContextCandidate {
                item_id,
                source: ContextSourceRef {
                    source_kind: ContextAuthority::ToolSchema,
                    trust_tier: None,
                    source_id: capability.as_str().to_owned(),
                    version: format!(
                        "{}@{}#{}",
                        entry.provider_id,
                        entry.provider_version,
                        entry.build_hash.as_str()
                    ),
                    reason: "candidate tool input schema".to_owned(),
                    content_hash: ContentHash::from_bytes(content.as_bytes()),
                    project_id: Some(request.project_id.clone()),
                },
                token_count: estimate_tokens(&content),
                content,
                hard_constraint: false,
                authorized: true,
                priority: 40,
            });
        }
        if request
            .candidates
            .iter()
            .any(|candidate| candidate.item_id == "repo-policy-summary")
        {
            return Err(CoreError::validation(
                "context candidates must not shadow repository policy summary",
            ));
        }
        let policy_epoch = repositories.policy().policy_epoch(&project.workspace_id)?;
        let policy_content = serde_json::json!({
            "policy_epoch": policy_epoch,
            "actions": [
                {"action": "local_compute", "requires_grant": false},
                {"action": "local_file_write", "requires_grant": false},
                {"action": "export", "requires_grant": true},
                {"action": "overwrite", "requires_grant": true},
                {"action": "network", "requires_grant": true},
                {"action": "paid", "requires_grant": true},
                {"action": "publish", "requires_grant": true},
                {"action": "model_call", "requires_grant": true},
                {"action": "irreversible", "requires_grant": true}
            ]
        })
        .to_string();
        candidates.push(ContextCandidate {
            item_id: "repo-policy-summary".to_owned(),
            source: ContextSourceRef {
                source_kind: ContextAuthority::Policy,
                trust_tier: None,
                source_id: "workspace-policy".to_owned(),
                version: format!("epoch-{policy_epoch}"),
                reason: "current workspace policy epoch and action defaults".to_owned(),
                content_hash: ContentHash::from_bytes(policy_content.as_bytes()),
                project_id: Some(request.project_id.clone()),
            },
            token_count: estimate_tokens(&policy_content),
            content: policy_content,
            hard_constraint: true,
            authorized: true,
            priority: 5,
        });
        candidates.extend(request.candidates.clone());
        build_context_bundle(
            request.project_id.clone(),
            request.revision_id.clone(),
            request.token_budget,
            candidates,
        )
    })
}

fn current_candidate(
    item_id: &str,
    source_kind: ContextAuthority,
    project_id: &autov_contracts::ids::ProjectId,
    source_id: &str,
    version: String,
    reason: &str,
    content: &str,
) -> ContextCandidate {
    ContextCandidate {
        item_id: item_id.to_owned(),
        source: ContextSourceRef {
            source_kind,
            trust_tier: None,
            source_id: source_id.to_owned(),
            version,
            reason: reason.to_owned(),
            content_hash: ContentHash::from_bytes(content.as_bytes()),
            project_id: Some(project_id.clone()),
        },
        content: content.to_owned(),
        token_count: estimate_tokens(content),
        hard_constraint: true,
        authorized: true,
        priority: 0,
    }
}

fn estimate_tokens(content: &str) -> u32 {
    u32::try_from(content.len().div_ceil(4))
        .unwrap_or(u32::MAX)
        .max(1)
}
