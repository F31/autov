use crate::component_packs;
use crate::content_library::effective_access;
use crate::content_refs::composition_asset_refs;
use crate::ids::short_hash;
use crate::plan::required_authorization_actions;
use crate::transaction::within_transaction;
use autov_contracts::canonical::{canonical_hash, sha256_hex};
use autov_contracts::checks::{
    CheckCounts, CheckCoverage, CheckIssue, CheckIssueDisposition, CheckIssueRevalidation,
    CheckPhase, CheckScope, CheckScopeStatus, CheckSeverity, CheckSnapshot, CheckTarget,
    ListChecksRequest, RecheckRequest, RevalidateCheckIssueRequest, CHECK_RULE_SET_VERSION,
};
use autov_contracts::composition::LayerContent;
use autov_contracts::content::{ContentHash, RightsUse};
use autov_contracts::delivery::{PolicyStatus, ReviewStatus, TechnicalStatus};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::job::JobState;
use autov_contracts::plan::{PlanBody, PlanEnvelope};
use autov_contracts::ports::{Repositories, UnitOfWork};
use autov_contracts::project::{Project, Revision};
use autov_contracts::quality_checks::{
    EvaluateQualityChecksRequest, Q0MediaCheckInput, Q1LimitedCheckInput, QualityCheckReport,
};
use serde::Serialize;

const ALL_SCOPES: [CheckScope; 7] = [
    CheckScope::Composition,
    CheckScope::Assets,
    CheckScope::Policy,
    CheckScope::Jobs,
    CheckScope::Delivery,
    CheckScope::Drafts,
    CheckScope::Analysis,
];

pub fn list_checks(
    uow: &mut dyn UnitOfWork,
    request: &ListChecksRequest,
    now_ms: i64,
) -> CoreResult<CheckSnapshot> {
    request.validate()?;
    build_snapshot(
        uow,
        &request.workspace_id,
        &request.project_id,
        &request.actor_id,
        request.revision_id.as_ref(),
        &request.scopes,
        now_ms,
    )
}

pub fn recheck(
    uow: &mut dyn UnitOfWork,
    request: &RecheckRequest,
    now_ms: i64,
) -> CoreResult<CheckSnapshot> {
    request.validate()?;
    build_snapshot(
        uow,
        &request.workspace_id,
        &request.project_id,
        &request.actor_id,
        request.revision_id.as_ref(),
        &request.scopes,
        now_ms,
    )
}

pub fn revalidate_check_issue(
    uow: &mut dyn UnitOfWork,
    request: &RevalidateCheckIssueRequest,
    now_ms: i64,
) -> CoreResult<CheckIssueRevalidation> {
    request.validate()?;
    let snapshot = build_snapshot(
        uow,
        &request.workspace_id,
        &request.project_id,
        &request.actor_id,
        request.revision_id.as_ref(),
        &[],
        now_ms,
    )?;
    let target_exists = within_transaction(uow, |repositories| {
        target_exists(
            repositories,
            &request.workspace_id,
            &request.project_id,
            &request.actor_id,
            &request.target,
        )
    })?;
    let issue = snapshot
        .issues
        .iter()
        .chain(snapshot.draft_issues.iter())
        .find(|issue| issue.issue_id == request.issue_id)
        .filter(|issue| issue.target == request.target)
        .cloned();
    let disposition = if !target_exists {
        CheckIssueDisposition::TargetMissing
    } else if snapshot.stale {
        CheckIssueDisposition::Stale
    } else if issue.is_some() {
        CheckIssueDisposition::Present
    } else {
        CheckIssueDisposition::Resolved
    };
    Ok(CheckIssueRevalidation {
        issue_id: request.issue_id.clone(),
        target: request.target.clone(),
        revision_id: snapshot.revision_id,
        head_revision_id: snapshot.head_revision_id,
        disposition,
        issue,
        target_exists,
        stale: snapshot.stale,
        snapshot_id: snapshot.snapshot_id,
        rule_set_version: snapshot.rule_set_version,
        rechecked_at_ms: now_ms,
    })
}

fn target_exists(
    repositories: &mut dyn Repositories,
    workspace_id: &autov_contracts::ids::WorkspaceId,
    project_id: &autov_contracts::ids::ProjectId,
    actor_id: &str,
    target: &CheckTarget,
) -> CoreResult<bool> {
    match target {
        CheckTarget::Project {
            project_id: target_project,
        } => Ok(target_project == project_id
            && repositories.projects().get_project(project_id)?.is_some()),
        CheckTarget::Revision { revision_id } => Ok(repositories
            .revisions()
            .get_revision(revision_id)?
            .is_some_and(|revision| &revision.project_id == project_id)),
        CheckTarget::Scene {
            revision_id,
            scene_id,
        } => {
            let Some(revision) = repositories.revisions().get_revision(revision_id)? else {
                return Ok(false);
            };
            Ok(&revision.project_id == project_id
                && revision
                    .composition
                    .scenes
                    .iter()
                    .any(|scene| &scene.id == scene_id))
        }
        CheckTarget::Layer {
            revision_id,
            scene_id,
            layer_id,
        } => {
            let Some(revision) = repositories.revisions().get_revision(revision_id)? else {
                return Ok(false);
            };
            Ok(&revision.project_id == project_id
                && revision.composition.scenes.iter().any(|scene| {
                    &scene.id == scene_id
                        && scene
                            .layers
                            .iter()
                            .any(|layer| layer.id.as_str() == layer_id)
                }))
        }
        CheckTarget::Asset {
            asset_id,
            content_hash,
        } => Ok(repositories
            .content()
            .get_asset(asset_id)?
            .is_some_and(|asset| &asset.content_hash == content_hash)),
        CheckTarget::Draft { draft_id } => Ok(repositories
            .projects()
            .list_editing_drafts(workspace_id, project_id, actor_id)?
            .iter()
            .any(|draft| &draft.draft_id == draft_id)),
        CheckTarget::Plan { plan_id } => {
            Ok(repositories.plans().list_plans()?.iter().any(|plan| {
                &plan.plan_id == plan_id
                    && plan.contract.scope.project_id() == Some(project_id)
                    && plan.contract.scope.workspace_id() == workspace_id
            }))
        }
        CheckTarget::Job { job_id } => Ok(repositories
            .jobs()
            .list_jobs()?
            .iter()
            .any(|job| &job.job_id == job_id)),
        CheckTarget::Acceptance { acceptance_id } => Ok(repositories
            .delivery()
            .list_acceptance_reports()?
            .iter()
            .any(|report| &report.acceptance_id == acceptance_id)),
    }
}

fn build_snapshot(
    uow: &mut dyn UnitOfWork,
    workspace_id: &autov_contracts::ids::WorkspaceId,
    project_id: &autov_contracts::ids::ProjectId,
    actor_id: &str,
    requested_revision: Option<&autov_contracts::ids::RevisionId>,
    requested_scopes: &[CheckScope],
    now_ms: i64,
) -> CoreResult<CheckSnapshot> {
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(project_id)?
            .ok_or_else(|| CoreError::not_found(format!("project {project_id} not found")))?;
        if project.workspace_id != *workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "check snapshot targets a different workspace",
            ));
        }
        let revision_id = requested_revision
            .cloned()
            .unwrap_or_else(|| project.head_revision_id.clone());
        let revision = repositories
            .revisions()
            .get_revision(&revision_id)?
            .ok_or_else(|| CoreError::not_found(format!("revision {revision_id} not found")))?;
        if revision.project_id != project.project_id {
            return Err(CoreError::validation(
                "check revision belongs to a different project",
            ));
        }
        let stale = revision.revision_id != project.head_revision_id;
        let mut issues = Vec::new();
        let mut draft_issues = Vec::new();
        let mut statuses = Vec::new();

        for scope in ALL_SCOPES {
            match scope {
                CheckScope::Composition => {
                    if let Err(error) = revision.composition.validate() {
                        push_issue(
                            &mut issues,
                            "composition.validate",
                            CheckScope::Composition,
                            CheckPhase::Editing,
                            CheckSeverity::Error,
                            CheckTarget::Revision {
                                revision_id: revision.revision_id.clone(),
                            },
                            error.message,
                            Vec::new(),
                            Some("修复 Composition 后重新检查".to_owned()),
                            false,
                        );
                    }
                    if let Err(error) = component_packs::validate_composition_component_state(
                        repositories,
                        &revision.composition,
                    ) {
                        push_issue(
                            &mut issues,
                            "composition.components",
                            CheckScope::Composition,
                            CheckPhase::Editing,
                            CheckSeverity::Error,
                            CheckTarget::Revision {
                                revision_id: revision.revision_id.clone(),
                            },
                            error.message,
                            Vec::new(),
                            Some("重新绑定或替换缺失/失效的组件".to_owned()),
                            false,
                        );
                    }
                    statuses.push(CheckScopeStatus {
                        scope,
                        coverage: CheckCoverage::Executed,
                        reason: None,
                        issue_count: 0,
                    });
                }
                CheckScope::Assets => {
                    check_assets(repositories, project_id, &revision, &mut issues)?;
                    statuses.push(CheckScopeStatus {
                        scope,
                        coverage: CheckCoverage::Executed,
                        reason: None,
                        issue_count: 0,
                    });
                }
                CheckScope::Policy => {
                    let plans =
                        production_plans_for(repositories, workspace_id, project_id, &revision)?;
                    let (coverage, reason) = if plans.is_empty() {
                        (
                            CheckCoverage::NotApplicable,
                            Some("no production plan for this revision".to_owned()),
                        )
                    } else {
                        check_policy(
                            repositories,
                            workspace_id,
                            project_id,
                            &plans,
                            now_ms,
                            &mut issues,
                        )?;
                        (CheckCoverage::Executed, None)
                    };
                    statuses.push(CheckScopeStatus {
                        scope,
                        coverage,
                        reason,
                        issue_count: 0,
                    });
                }
                CheckScope::Jobs => {
                    let plans =
                        production_plans_for(repositories, workspace_id, project_id, &revision)?;
                    let plan_ids = plans
                        .iter()
                        .map(|plan| plan.plan_id.clone())
                        .collect::<std::collections::BTreeSet<_>>();
                    let jobs = repositories
                        .jobs()
                        .list_jobs()?
                        .into_iter()
                        .filter(|job| plan_ids.contains(&job.plan_id))
                        .collect::<Vec<_>>();
                    for job in &jobs {
                        match job.state {
                            JobState::Failed => push_issue(
                                &mut issues,
                                "job.failed",
                                CheckScope::Jobs,
                                CheckPhase::PostProduction,
                                CheckSeverity::Error,
                                CheckTarget::Job {
                                    job_id: job.job_id.clone(),
                                },
                                "production job failed".to_owned(),
                                Vec::new(),
                                Some("查看失败任务并修复后重新运行".to_owned()),
                                false,
                            ),
                            JobState::Cancelled => push_issue(
                                &mut issues,
                                "job.cancelled",
                                CheckScope::Jobs,
                                CheckPhase::PostProduction,
                                CheckSeverity::Info,
                                CheckTarget::Job {
                                    job_id: job.job_id.clone(),
                                },
                                "production job was cancelled".to_owned(),
                                Vec::new(),
                                Some("如需交付请重新发起任务".to_owned()),
                                false,
                            ),
                            state if !state.is_terminal() => push_issue(
                                &mut issues,
                                "job.in_progress",
                                CheckScope::Jobs,
                                CheckPhase::PostProduction,
                                CheckSeverity::Info,
                                CheckTarget::Job {
                                    job_id: job.job_id.clone(),
                                },
                                format!("production job is {:?}", state),
                                Vec::new(),
                                Some("等待任务完成或查看任务状态".to_owned()),
                                false,
                            ),
                            _ => {}
                        }
                    }
                    let (coverage, reason) = if jobs.is_empty() {
                        (
                            CheckCoverage::NotGenerated,
                            Some("no job for this revision's production plans".to_owned()),
                        )
                    } else {
                        (CheckCoverage::Executed, None)
                    };
                    statuses.push(CheckScopeStatus {
                        scope,
                        coverage,
                        reason,
                        issue_count: 0,
                    });
                }
                CheckScope::Delivery => {
                    let plans =
                        production_plans_for(repositories, workspace_id, project_id, &revision)?;
                    let plan_ids = plans
                        .iter()
                        .map(|plan| plan.plan_id.clone())
                        .collect::<std::collections::BTreeSet<_>>();
                    let reports = repositories
                        .delivery()
                        .list_acceptance_reports()?
                        .into_iter()
                        .filter(|report| {
                            plan_ids.contains(&report.plan_id)
                                && report
                                    .revision_id
                                    .as_ref()
                                    .is_none_or(|id| id == &revision.revision_id)
                        })
                        .collect::<Vec<_>>();
                    for report in &reports {
                        if report.evidence_refs.is_empty() {
                            push_issue(
                                &mut issues,
                                "delivery.missing_evidence",
                                CheckScope::Delivery,
                                CheckPhase::Review,
                                CheckSeverity::Error,
                                CheckTarget::Acceptance {
                                    acceptance_id: report.acceptance_id.clone(),
                                },
                                "acceptance report has no evidence_ref".to_owned(),
                                Vec::new(),
                                Some("重新生成检查证据后再验收".to_owned()),
                                true,
                            );
                        }
                        for output in &report.required_outputs {
                            if !output.satisfied || output.artifacts.is_empty() {
                                push_issue(
                                    &mut issues,
                                    "delivery.output_missing",
                                    CheckScope::Delivery,
                                    CheckPhase::PostProduction,
                                    CheckSeverity::Error,
                                    CheckTarget::Acceptance {
                                        acceptance_id: report.acceptance_id.clone(),
                                    },
                                    format!(
                                        "required output {} is missing artifacts or not satisfied",
                                        output.node_id
                                    ),
                                    Vec::new(),
                                    Some("重新生成必交产物后再验收".to_owned()),
                                    true,
                                );
                            }
                        }
                        match report.technical_status {
                            TechnicalStatus::Failed => push_issue(
                                &mut issues,
                                "delivery.technical_failed",
                                CheckScope::Delivery,
                                CheckPhase::PostProduction,
                                CheckSeverity::Error,
                                CheckTarget::Acceptance {
                                    acceptance_id: report.acceptance_id.clone(),
                                },
                                "acceptance technical status is failed".to_owned(),
                                Vec::new(),
                                Some("修复技术检查失败项并重新生成验收报告".to_owned()),
                                false,
                            ),
                            TechnicalStatus::Pending => push_issue(
                                &mut issues,
                                "delivery.technical_pending",
                                CheckScope::Delivery,
                                CheckPhase::PostProduction,
                                CheckSeverity::Warning,
                                CheckTarget::Acceptance {
                                    acceptance_id: report.acceptance_id.clone(),
                                },
                                "acceptance technical status is pending".to_owned(),
                                Vec::new(),
                                Some("完成技术检查后重新验收".to_owned()),
                                false,
                            ),
                            TechnicalStatus::Passed => {}
                        }
                        if report.policy_status == PolicyStatus::Missing {
                            push_issue(
                                &mut issues,
                                "delivery.policy_missing",
                                CheckScope::Delivery,
                                CheckPhase::Review,
                                CheckSeverity::Error,
                                CheckTarget::Acceptance {
                                    acceptance_id: report.acceptance_id.clone(),
                                },
                                "acceptance policy status is missing".to_owned(),
                                Vec::new(),
                                Some("补齐授权/策略记录后再验收".to_owned()),
                                true,
                            );
                        }
                        match report.review_status {
                            ReviewStatus::Pending => push_issue(
                                &mut issues,
                                "delivery.review_pending",
                                CheckScope::Delivery,
                                CheckPhase::Review,
                                CheckSeverity::Info,
                                CheckTarget::Acceptance {
                                    acceptance_id: report.acceptance_id.clone(),
                                },
                                "acceptance report is waiting for review".to_owned(),
                                Vec::new(),
                                Some("由有权人员完成人工审阅".to_owned()),
                                false,
                            ),
                            ReviewStatus::Rejected => push_issue(
                                &mut issues,
                                "delivery.review_rejected",
                                CheckScope::Delivery,
                                CheckPhase::Review,
                                CheckSeverity::Error,
                                CheckTarget::Acceptance {
                                    acceptance_id: report.acceptance_id.clone(),
                                },
                                "acceptance report was rejected".to_owned(),
                                Vec::new(),
                                Some("处理审阅意见后重新生成或复查".to_owned()),
                                false,
                            ),
                            ReviewStatus::Accepted => {}
                        }
                    }
                    let (coverage, reason) = if reports.is_empty() {
                        (
                            CheckCoverage::NotGenerated,
                            Some("no acceptance report for this revision".to_owned()),
                        )
                    } else {
                        (CheckCoverage::Executed, None)
                    };
                    statuses.push(CheckScopeStatus {
                        scope,
                        coverage,
                        reason,
                        issue_count: 0,
                    });
                }
                CheckScope::Drafts => {
                    check_drafts(
                        repositories,
                        workspace_id,
                        project_id,
                        actor_id,
                        &project,
                        &mut draft_issues,
                    )?;
                    statuses.push(CheckScopeStatus {
                        scope,
                        coverage: CheckCoverage::Executed,
                        reason: None,
                        issue_count: 0,
                    });
                }
                CheckScope::Analysis => statuses.push(CheckScopeStatus {
                    scope,
                    coverage: CheckCoverage::NotApplicable,
                    reason: Some("no analysis records in this workspace".to_owned()),
                    issue_count: 0,
                }),
            }
        }

        let mut snapshot_issues = issues;
        let mut snapshot_draft_issues = draft_issues;
        let mut scopes = statuses;
        if !requested_scopes.is_empty() {
            scopes.retain(|status| requested_scopes.contains(&status.scope));
            snapshot_issues.retain(|issue| requested_scopes.contains(&issue.scope));
            if !requested_scopes.contains(&CheckScope::Drafts) {
                snapshot_draft_issues.clear();
            }
        }
        for status in &mut scopes {
            status.issue_count = match status.scope {
                CheckScope::Drafts => snapshot_draft_issues.len() as u32,
                _ => snapshot_issues
                    .iter()
                    .filter(|issue| issue.scope == status.scope)
                    .count() as u32,
            };
            if stale && status.coverage == CheckCoverage::Executed {
                status.coverage = CheckCoverage::Stale;
                status.reason = Some("revision is not current head; recheck required".to_owned());
            }
        }
        snapshot_issues.sort_by(|left, right| left.issue_id.cmp(&right.issue_id));
        snapshot_issues.dedup_by(|left, right| left.issue_id == right.issue_id);
        snapshot_draft_issues.sort_by(|left, right| left.issue_id.cmp(&right.issue_id));
        snapshot_draft_issues.dedup_by(|left, right| left.issue_id == right.issue_id);
        let counts = count_issues(&snapshot_issues);
        let draft_counts = count_issues(&snapshot_draft_issues);
        let complete = !stale
            && scopes.iter().all(|status| {
                status.scope == CheckScope::Drafts
                    || matches!(
                        status.coverage,
                        CheckCoverage::Executed | CheckCoverage::NotApplicable
                    )
            });
        let input_digest = ContentHash::new(canonical_hash(&CheckDigest {
            rule_set_version: CHECK_RULE_SET_VERSION,
            workspace_id,
            project_id,
            revision_id: &revision.revision_id,
            head_revision_id: &project.head_revision_id,
            actor_id,
            scopes: requested_scopes,
        })?)?;
        let snapshot_id = format!(
            "check-{}",
            short_hash(&[input_digest.as_str(), &now_ms.to_string()], 24)
        );
        Ok(CheckSnapshot {
            snapshot_id,
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            revision_id: revision.revision_id,
            head_revision_id: project.head_revision_id.clone(),
            stale,
            stale_reason: if stale {
                Some("revision is not current head; recheck required".to_owned())
            } else {
                None
            },
            rule_set_version: CHECK_RULE_SET_VERSION.to_owned(),
            input_digest,
            generated_at_ms: now_ms,
            scopes,
            counts,
            issues: snapshot_issues,
            draft_counts,
            draft_issues: snapshot_draft_issues,
            complete,
            passed: complete && counts.blocking == 0,
        })
    })
}

fn check_assets(
    repositories: &mut dyn Repositories,
    project_id: &autov_contracts::ids::ProjectId,
    revision: &Revision,
    issues: &mut Vec<CheckIssue>,
) -> CoreResult<()> {
    let mut reported_missing = std::collections::BTreeSet::new();
    for asset in composition_asset_refs(&revision.composition) {
        let target = CheckTarget::Asset {
            asset_id: asset.asset_id.clone(),
            content_hash: asset.content_hash.clone(),
        };
        let Some(stored) = repositories.content().get_asset(&asset.asset_id)? else {
            if reported_missing.insert(asset.asset_id.clone()) {
                push_issue(
                    issues,
                    "asset.missing",
                    CheckScope::Assets,
                    CheckPhase::PreProduction,
                    CheckSeverity::Error,
                    target,
                    format!("referenced asset {} is missing", asset.asset_id),
                    Vec::new(),
                    Some("重新导入或重定位该素材".to_owned()),
                    true,
                );
            }
            continue;
        };
        let mut asset_failed = false;
        if stored.content_hash != asset.content_hash {
            push_issue(
                issues,
                "asset.version",
                CheckScope::Assets,
                CheckPhase::PreProduction,
                CheckSeverity::Error,
                target.clone(),
                format!("asset {} hash mismatch", asset.asset_id),
                Vec::new(),
                Some("重新选择该素材的正确版本".to_owned()),
                false,
            );
            asset_failed = true;
        }
        if stored.rights.access_right == autov_contracts::content::RightsStatus::Rejected
            || stored.rights.use_right == autov_contracts::content::RightsStatus::Rejected
        {
            push_issue(
                issues,
                "asset.revoked",
                CheckScope::Assets,
                CheckPhase::PreProduction,
                CheckSeverity::Error,
                target.clone(),
                format!("asset {} access was revoked", asset.asset_id),
                vec![asset.content_hash.clone()],
                Some("重新取得授权或替换该素材".to_owned()),
                true,
            );
            asset_failed = true;
        } else {
            for rights_use in [RightsUse::Access, RightsUse::Use] {
                if !stored.rights.permits(rights_use) {
                    push_issue(
                        issues,
                        "asset.rights",
                        CheckScope::Assets,
                        CheckPhase::PreProduction,
                        CheckSeverity::Error,
                        target.clone(),
                        format!(
                            "asset {} has not declared the required {} right",
                            asset.asset_id,
                            match rights_use {
                                RightsUse::Access => "access",
                                RightsUse::Use => "use",
                                _ => "required",
                            }
                        ),
                        vec![asset.content_hash.clone()],
                        Some("补充授权记录后再使用该素材".to_owned()),
                        true,
                    );
                    asset_failed = true;
                }
            }
        }
        let access = effective_access(repositories, &asset.asset_id)?;
        if !access.permits_project(project_id) {
            push_issue(
                issues,
                "asset.scope",
                CheckScope::Assets,
                CheckPhase::PreProduction,
                CheckSeverity::Error,
                target,
                format!(
                    "asset {} is not in this project's access scope",
                    asset.asset_id
                ),
                vec![asset.content_hash.clone()],
                Some("重新授权或替换该素材".to_owned()),
                true,
            );
            asset_failed = true;
        }
        if asset_failed {
            continue;
        }
    }
    for scene in &revision.composition.scenes {
        for layer in &scene.layers {
            let LayerContent::Image(image) = &layer.content else {
                continue;
            };
            let representations = repositories
                .content()
                .list_representations(&image.asset.asset_id)?;
            let production_ready = representations.iter().any(|representation| {
                representation
                    .representation_kind
                    .production_input_allowed()
                    && representation.content_hash == image.asset.content_hash
            });
            if !production_ready {
                push_issue(
                    issues,
                    "asset.production_representation",
                    CheckScope::Assets,
                    CheckPhase::PreProduction,
                    CheckSeverity::Error,
                    CheckTarget::Layer {
                        revision_id: revision.revision_id.clone(),
                        scene_id: scene.id.clone(),
                        layer_id: layer.id.as_str().to_owned(),
                    },
                    format!(
                        "image layer {} has no production-ready Original or Mezzanine representation",
                        layer.id
                    ),
                    vec![image.asset.content_hash.clone()],
                    Some("生成或登记可生产的原始/中间表示".to_owned()),
                    true,
                );
            }
        }
    }
    Ok(())
}

fn production_plans_for(
    repositories: &mut dyn Repositories,
    workspace_id: &autov_contracts::ids::WorkspaceId,
    project_id: &autov_contracts::ids::ProjectId,
    revision: &Revision,
) -> CoreResult<Vec<PlanEnvelope>> {
    Ok(repositories
        .plans()
        .list_plans()?
        .into_iter()
        .filter(|plan| {
            plan.contract
                .scope
                .project_id()
                .is_some_and(|id| id == project_id)
                && plan.contract.scope.workspace_id() == workspace_id
                && matches!(
                    &plan.contract.body,
                    PlanBody::Production(production)
                        if production.revision_id == revision.revision_id
                )
        })
        .collect())
}

fn check_policy(
    repositories: &mut dyn Repositories,
    workspace_id: &autov_contracts::ids::WorkspaceId,
    project_id: &autov_contracts::ids::ProjectId,
    plans: &[PlanEnvelope],
    now_ms: i64,
    issues: &mut Vec<CheckIssue>,
) -> CoreResult<()> {
    let policy_epoch = repositories.policy().policy_epoch(workspace_id)?;
    for plan in plans {
        if plan
            .contract
            .expiry_ms
            .is_some_and(|expiry_ms| expiry_ms <= now_ms)
        {
            push_issue(
                issues,
                "plan.expired",
                CheckScope::Policy,
                CheckPhase::PreProduction,
                CheckSeverity::Error,
                CheckTarget::Plan {
                    plan_id: plan.plan_id.clone(),
                },
                "production plan is expired".to_owned(),
                Vec::new(),
                Some("重新生成生产计划后再执行".to_owned()),
                false,
            );
        }
        let required_actions = required_authorization_actions(&plan.contract);
        let grants = repositories.policy().list_grants_for_plan(&plan.plan_id)?;
        for action in required_actions {
            let satisfied = grants.iter().any(|grant| {
                grant.action == action
                    && &grant.workspace_id == workspace_id
                    && grant.project_id.as_ref() == Some(project_id)
                    && grant.plan_hash.as_ref() == Some(&plan.canonical_plan_hash)
                    && grant.policy_epoch == policy_epoch
                    && !grant.revoked
                    && grant.remaining_uses > 0
                    && grant.issued_at_ms <= now_ms
                    && grant
                        .expires_at_ms
                        .is_none_or(|expires_at_ms| now_ms <= expires_at_ms)
            });
            if !satisfied {
                push_issue(
                    issues,
                    "policy.missing_approval",
                    CheckScope::Policy,
                    CheckPhase::PreProduction,
                    CheckSeverity::Error,
                    CheckTarget::Plan {
                        plan_id: plan.plan_id.clone(),
                    },
                    format!("production plan is missing approval for {action:?}"),
                    Vec::new(),
                    Some("通过可信渠道补齐对应授权后再启动".to_owned()),
                    true,
                );
            }
        }
    }
    Ok(())
}

fn check_drafts(
    repositories: &mut dyn Repositories,
    workspace_id: &autov_contracts::ids::WorkspaceId,
    project_id: &autov_contracts::ids::ProjectId,
    actor_id: &str,
    project: &Project,
    draft_issues: &mut Vec<CheckIssue>,
) -> CoreResult<()> {
    for draft in repositories
        .projects()
        .list_editing_drafts(workspace_id, project_id, actor_id)?
    {
        let target = CheckTarget::Draft {
            draft_id: draft.draft_id.clone(),
        };
        if draft.base_revision_id != project.head_revision_id {
            push_issue(
                draft_issues,
                "draft.base_stale",
                CheckScope::Drafts,
                CheckPhase::Editing,
                CheckSeverity::Warning,
                target.clone(),
                format!(
                    "draft targets revision {} but project head is {}",
                    draft.base_revision_id, project.head_revision_id
                ),
                Vec::new(),
                Some("重新读取并预演后再采用该草稿".to_owned()),
                false,
            );
        }
        for asset in &draft.asset_refs {
            let available = repositories
                .content()
                .get_asset(&asset.asset_id)?
                .is_some_and(|stored| {
                    stored.content_hash == asset.content_hash
                        && stored.rights.permits(RightsUse::Access)
                        && stored.rights.permits(RightsUse::Use)
                });
            if !available {
                push_issue(
                    draft_issues,
                    "draft.asset_unavailable",
                    CheckScope::Drafts,
                    CheckPhase::Editing,
                    CheckSeverity::Error,
                    target.clone(),
                    format!("draft references unavailable asset {}", asset.asset_id),
                    vec![asset.content_hash.clone()],
                    Some("重新选择授权素材或放弃该草稿".to_owned()),
                    true,
                );
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
// The helper mirrors the immutable CheckIssue fields one-for-one so every
// callsite explicitly states rule, scope, phase, severity and evidence.
fn push_issue(
    issues: &mut Vec<CheckIssue>,
    rule_id: &str,
    scope: CheckScope,
    phase: CheckPhase,
    severity: CheckSeverity,
    target: CheckTarget,
    message: String,
    evidence_refs: Vec<ContentHash>,
    suggestion: Option<String>,
    missing_evidence: bool,
) {
    let target_json = serde_json::to_string(&target).unwrap_or_else(|_| "unknown".to_owned());
    let identity = format!("{rule_id}|{target_json}|{message}");
    let issue_id = format!("issue-{}", &sha256_hex(identity.as_bytes())[..24]);
    issues.push(CheckIssue {
        issue_id,
        rule_id: rule_id.to_owned(),
        rule_version: CHECK_RULE_SET_VERSION.to_owned(),
        scope,
        phase,
        severity,
        target,
        message,
        evidence_refs,
        suggestion,
        missing_evidence,
    });
}

fn count_issues(issues: &[CheckIssue]) -> CheckCounts {
    let mut counts = CheckCounts::default();
    for issue in issues {
        counts.total += 1;
        match issue.severity {
            CheckSeverity::Error => counts.error += 1,
            CheckSeverity::Warning => counts.warning += 1,
            CheckSeverity::Info => counts.info += 1,
        }
        if issue.severity == CheckSeverity::Error {
            counts.blocking += 1;
        }
    }
    counts
}

pub fn evaluate_q0_media_checks(input: &Q0MediaCheckInput) -> Vec<CheckIssue> {
    let mut issues = Vec::new();
    let invalid_measurement = !input.silence_ratio.is_finite()
        || !(0.0..=1.0).contains(&input.silence_ratio)
        || input
            .integrated_lufs
            .is_some_and(|value| !value.is_finite())
        || input.true_peak_dbfs.is_some_and(|value| !value.is_finite());
    if invalid_measurement {
        push_issue(
            &mut issues,
            "q0.measurement_invalid",
            CheckScope::Delivery,
            CheckPhase::PostProduction,
            CheckSeverity::Error,
            input.target.clone(),
            "media measurements are non-finite or outside their valid range".to_owned(),
            input.evidence_refs.clone(),
            Some("re-probe the rendered output before accepting it".to_owned()),
            true,
        );
        return issues;
    }
    let mut add = |rule: &str, severity: CheckSeverity, message: String, suggestion: &str| {
        push_issue(
            &mut issues,
            rule,
            CheckScope::Delivery,
            CheckPhase::PostProduction,
            severity,
            input.target.clone(),
            message,
            input.evidence_refs.clone(),
            Some(suggestion.to_owned()),
            false,
        );
    };
    if !input.decode_ok {
        add(
            "q0.decode",
            CheckSeverity::Error,
            "output could not be decoded".to_owned(),
            "decode the output again and inspect the encoder failure",
        );
    }
    if input.frame_count != input.expected_frame_count {
        add(
            "q0.frame_count",
            CheckSeverity::Error,
            format!(
                "decoded frame count {} differs from expected {}",
                input.frame_count, input.expected_frame_count
            ),
            "verify the resolved timeline duration and encoder frame count",
        );
    }
    if input.duration_ms.abs_diff(input.expected_duration_ms) > 50 {
        add(
            "q0.duration",
            CheckSeverity::Error,
            format!(
                "decoded duration {}ms differs from expected {}ms by more than 50ms",
                input.duration_ms, input.expected_duration_ms
            ),
            "check timeline duration, stream selection and encoder trimming",
        );
    }
    if input.stream_count != input.expected_stream_count {
        add(
            "q0.stream_count",
            CheckSeverity::Error,
            format!(
                "stream count {} differs from expected {}",
                input.stream_count, input.expected_stream_count
            ),
            "verify the container streams and remux outputs",
        );
    }
    if input.subtitle_stream_count < input.expected_subtitle_stream_count {
        add(
            "q0.subtitle_streams",
            CheckSeverity::Error,
            format!(
                "subtitle streams {} are fewer than expected {}",
                input.subtitle_stream_count, input.expected_subtitle_stream_count
            ),
            "embed the required subtitles or correct the expected output contract",
        );
    }
    if input.has_audio {
        match input.integrated_lufs {
            Some(lufs) if (-20.0..=-14.0).contains(&lufs) => {}
            Some(lufs) => add(
                "q0.loudness",
                CheckSeverity::Warning,
                format!("integrated loudness {lufs:.1} LUFS is outside -20..-14 LUFS"),
                "review gain, normalization and the target loudness range",
            ),
            None => add(
                "q0.loudness",
                CheckSeverity::Warning,
                "integrated loudness measurement is missing".to_owned(),
                "measure the rendered audio loudness before accepting it",
            ),
        }
        match input.true_peak_dbfs {
            Some(peak) if peak <= -1.0 => {}
            Some(peak) => add(
                "q0.true_peak",
                CheckSeverity::Error,
                format!("true peak {peak:.2} dBFS exceeds -1.0 dBFS"),
                "reduce output gain or apply a true-peak limiter",
            ),
            None => add(
                "q0.true_peak",
                CheckSeverity::Warning,
                "true peak measurement is missing".to_owned(),
                "measure the rendered audio true peak before accepting it",
            ),
        }
    }
    if input.silence_ratio > 0.35 {
        add(
            "q0.silence",
            CheckSeverity::Warning,
            format!(
                "silence ratio {:.1}% exceeds 35%",
                input.silence_ratio * 100.0
            ),
            "review silence detection, source audio and timeline gaps",
        );
    }
    if input.sync_offset_ms.unsigned_abs() > 100 {
        add(
            "q0.sync",
            CheckSeverity::Error,
            format!(
                "audio/video sync offset {}ms exceeds 100ms",
                input.sync_offset_ms
            ),
            "review audio offset, speed and timeline placement",
        );
    }
    if !input.color_valid {
        add(
            "q0.color",
            CheckSeverity::Warning,
            "color metadata or sampled colors failed validation".to_owned(),
            "review color tags, transfer characteristics and sampled output frames",
        );
    }
    issues
}

fn joined_or_skip(values: &[String]) -> Option<String> {
    if values.is_empty() {
        None
    } else {
        Some(values.join(", "))
    }
}

pub fn evaluate_q1_limited_checks(input: &Q1LimitedCheckInput) -> Vec<CheckIssue> {
    let mut issues = Vec::new();
    let mut add = |rule: &str, severity: CheckSeverity, message: String, suggestion: &str| {
        push_issue(
            &mut issues,
            rule,
            CheckScope::Composition,
            CheckPhase::Editing,
            severity,
            input.target.clone(),
            message,
            input.evidence_refs.clone(),
            Some(suggestion.to_owned()),
            false,
        );
    };
    if let Some(items) = joined_or_skip(&input.missing_fonts) {
        add(
            "q1.missing_font",
            CheckSeverity::Warning,
            format!("missing fonts: {items}"),
            "bind a bundle font or choose an available fallback",
        );
    }
    if let Some(items) = joined_or_skip(&input.overflow_objects) {
        add(
            "q1.overflow",
            CheckSeverity::Warning,
            format!("text may overflow its bounds: {items}"),
            "shorten the text or increase the text box bounds",
        );
    }
    if let Some(items) = joined_or_skip(&input.occlusion_risks) {
        add(
            "q1.occlusion_risk",
            CheckSeverity::Warning,
            format!("possible key-content occlusion: {items}"),
            "choose a safer reframe preset or adjust the crop manually",
        );
    }
    if let Some(items) = joined_or_skip(&input.missing_items) {
        add(
            "q1.missing_item",
            CheckSeverity::Error,
            format!("required referenced items are missing: {items}"),
            "restore the referenced asset, component or source item",
        );
    }
    if let Some(items) = joined_or_skip(&input.unresolved_parameters) {
        add(
            "q1.unresolved_parameter",
            CheckSeverity::Warning,
            format!("unresolved component parameters: {items}"),
            "fill the required slot or parameter before production",
        );
    }
    issues
}

pub fn evaluate_quality_check_report(
    request: &EvaluateQualityChecksRequest,
) -> CoreResult<QualityCheckReport> {
    request.validate()?;
    let mut issues = Vec::new();
    for input in &request.q0 {
        issues.extend(evaluate_q0_media_checks(input));
    }
    for input in &request.q1 {
        issues.extend(evaluate_q1_limited_checks(input));
    }
    let counts = count_issues(&issues);
    Ok(QualityCheckReport {
        issues,
        counts,
        blocking: counts.blocking > 0,
    })
}

pub fn merge_quality_check_report(
    snapshot: &mut CheckSnapshot,
    report: &QualityCheckReport,
) -> CoreResult<()> {
    for issue in &report.issues {
        if !snapshot
            .issues
            .iter()
            .any(|existing| existing.issue_id == issue.issue_id)
        {
            snapshot.issues.push(issue.clone());
        }
    }
    snapshot
        .issues
        .sort_by(|left, right| left.issue_id.cmp(&right.issue_id));
    snapshot
        .issues
        .dedup_by(|left, right| left.issue_id == right.issue_id);
    snapshot.counts = count_issues(&snapshot.issues);
    for status in &mut snapshot.scopes {
        status.issue_count = match status.scope {
            CheckScope::Drafts => snapshot.draft_issues.len() as u32,
            scope => snapshot
                .issues
                .iter()
                .filter(|issue| issue.scope == scope)
                .count() as u32,
        };
    }
    snapshot.passed = snapshot.complete && snapshot.counts.blocking == 0;
    Ok(())
}

#[derive(Serialize)]
struct CheckDigest<'a> {
    rule_set_version: &'a str,
    workspace_id: &'a autov_contracts::ids::WorkspaceId,
    project_id: &'a autov_contracts::ids::ProjectId,
    revision_id: &'a autov_contracts::ids::RevisionId,
    head_revision_id: &'a autov_contracts::ids::RevisionId,
    actor_id: &'a str,
    scopes: &'a [CheckScope],
}
