//! Acceptance reports separate technical job success from review and delivery
//! acceptance. The report is an immutable snapshot of the job/plan/revision it
//! evaluates; a later revision needs a new job and a new report.

use crate::plan::required_authorization_actions;
use crate::transaction::within_transaction;
use autov_contracts::content::{Artifact, ArtifactRef};
use autov_contracts::delivery::{
    AcceptanceReport, DeliveryStatus, ExportReceipt, PolicyStatus, RequiredOutput, ReviewDecision,
    ReviewRecord, ReviewStatus, TechnicalStatus,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{
    AcceptanceId, ArtifactId, JobId, NodeId, ProjectId, ReviewId, WorkspaceId,
};
use autov_contracts::job::{AttemptState, JobState};
use autov_contracts::plan::PlanBody;
use autov_contracts::ports::UnitOfWork;
use std::collections::BTreeSet;

pub fn get_acceptance_report(
    uow: &mut dyn UnitOfWork,
    job_id: &JobId,
) -> CoreResult<Option<AcceptanceReport>> {
    within_transaction(uow, |repositories| {
        repositories.delivery().get_acceptance_report(job_id)
    })
}

pub fn list_project_acceptance_reports(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    project_id: &ProjectId,
) -> CoreResult<Vec<AcceptanceReport>> {
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(project_id)?
            .ok_or_else(|| CoreError::not_found(format!("project {project_id} not found")))?;
        if project.workspace_id != *workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "delivery list targets a different workspace",
            ));
        }
        let plan_ids = repositories
            .plans()
            .list_plans()?
            .into_iter()
            .filter(|plan| plan.contract.scope.project_id() == Some(project_id))
            .map(|plan| plan.plan_id)
            .collect::<BTreeSet<_>>();
        let job_ids = repositories
            .jobs()
            .list_jobs()?
            .into_iter()
            .filter(|job| plan_ids.contains(&job.plan_id))
            .map(|job| job.job_id)
            .collect::<BTreeSet<_>>();
        let mut reports = repositories
            .delivery()
            .list_acceptance_reports()?
            .into_iter()
            .filter(|report| {
                report.project_id.as_ref() == Some(project_id) || job_ids.contains(&report.job_id)
            })
            .collect::<Vec<_>>();
        reports.sort_by(|left, right| {
            left.created_at_ms.cmp(&right.created_at_ms).then_with(|| {
                left.acceptance_id
                    .as_str()
                    .cmp(right.acceptance_id.as_str())
            })
        });
        Ok(reports)
    })
}

pub fn create_acceptance_report(
    uow: &mut dyn UnitOfWork,
    job_id: &JobId,
    now_ms: i64,
) -> CoreResult<AcceptanceReport> {
    within_transaction(uow, |repositories| {
        if let Some(existing) = repositories.delivery().get_acceptance_report(job_id)? {
            return Ok(existing);
        }
        let job = repositories
            .jobs()
            .get_job(job_id)?
            .ok_or_else(|| CoreError::not_found(format!("job {job_id} was not found")))?;
        if !job.state.is_terminal() {
            return Err(CoreError::validation(
                "acceptance reports require a terminal job",
            ));
        }
        let plan = repositories
            .plans()
            .get_plan(&job.plan_id)?
            .ok_or_else(|| CoreError::not_found(format!("plan {} was not found", job.plan_id)))?;
        plan.verify_hash()?;
        let production = match &plan.contract.body {
            PlanBody::Production(production) => Some(production),
            _ => None,
        };
        let project_id = plan.contract.scope.project_id().cloned();
        if production.is_some() && project_id.is_none() {
            return Err(CoreError::validation(
                "production plan must have a project scope",
            ));
        }
        let revision_id = production.map(|production| production.revision_id.clone());
        let goal = if let Some(project_id) = &project_id {
            let project = repositories
                .projects()
                .get_project(project_id)?
                .ok_or_else(|| {
                    CoreError::not_found(format!("project {project_id} was not found"))
                })?;
            if let Some(production) = production {
                let revision = repositories
                    .revisions()
                    .get_revision(&production.revision_id)?
                    .ok_or_else(|| {
                        CoreError::not_found(format!(
                            "revision {} was not found",
                            production.revision_id
                        ))
                    })?;
                if revision.project_id != *project_id {
                    return Err(CoreError::validation(
                        "production revision belongs to a different project",
                    ));
                }
            }
            Some(project.goal.clone())
        } else {
            None
        };

        let outgoing = plan
            .contract
            .graph
            .edges
            .iter()
            .map(|edge| edge.from.clone())
            .collect::<BTreeSet<NodeId>>();
        let terminal_nodes = plan
            .contract
            .graph
            .nodes
            .iter()
            .filter(|node| !outgoing.contains(&node.node_id))
            .collect::<Vec<_>>();
        let mut warnings = BTreeSet::new();
        if terminal_nodes.is_empty() {
            warnings.insert("plan has no terminal output node".to_owned());
        }
        let mut required_outputs = Vec::new();
        let mut evidence_refs = BTreeSet::from([plan.canonical_plan_hash.clone()]);
        for node in &terminal_nodes {
            let attempt = repositories.jobs().latest_attempt(job_id, &node.node_id)?;
            let mut artifacts = Vec::new();
            let mut missing = false;
            if let Some(attempt) = attempt {
                if attempt.state == AttemptState::Succeeded {
                    for result in attempt.result_refs {
                        match repositories.content().get_artifact(&result.artifact_id)? {
                            Some(artifact)
                                if artifact.content_hash == result.content_hash
                                    && artifact.kind == node.output_contract.artifact_kind
                                    && artifact.media_type == node.output_contract.media_type =>
                            {
                                evidence_refs.insert(artifact.content_hash.clone());
                                artifacts.push(ArtifactRef::new(
                                    artifact.artifact_id,
                                    artifact.content_hash,
                                ));
                            }
                            Some(_) => {
                                missing = true;
                                warnings.insert(format!(
                                    "output artifact {} does not satisfy node {}",
                                    result.artifact_id, node.node_id
                                ));
                            }
                            None => {
                                missing = true;
                                warnings.insert(format!(
                                    "output artifact {} for node {} is missing",
                                    result.artifact_id, node.node_id
                                ));
                            }
                        }
                    }
                }
            }
            let satisfied = !missing && !artifacts.is_empty();
            if !satisfied {
                warnings.insert(format!(
                    "terminal node {} does not have a verified output",
                    node.node_id
                ));
            }
            required_outputs.push(RequiredOutput {
                node_id: node.node_id.clone(),
                media_type: node.output_contract.media_type.clone(),
                artifact_kind: node.output_contract.artifact_kind,
                satisfied,
                artifacts,
            });
        }
        let outputs_satisfied =
            !required_outputs.is_empty() && required_outputs.iter().all(|output| output.satisfied);
        let technical_status = if job.state == JobState::Succeeded && outputs_satisfied {
            TechnicalStatus::Passed
        } else {
            TechnicalStatus::Failed
        };
        if matches!(technical_status, TechnicalStatus::Failed) {
            if let Some(reason) = &job.terminal_reason {
                warnings.insert(format!("job terminal reason: {reason}"));
            }
        }

        let required_actions = required_authorization_actions(&plan.contract);
        let policy_status = if required_actions.is_empty() {
            PolicyStatus::NotRequired
        } else {
            let entry_id = format!(
                "budget-{}-{}",
                job.job_id,
                &plan.canonical_plan_hash.as_str()[..16]
            );
            if repositories.policy().get_budget_entry(&entry_id)?.is_some() {
                PolicyStatus::Satisfied
            } else {
                warnings
                    .insert("required policy authorization has no budget ledger entry".to_owned());
                PolicyStatus::Missing
            }
        };
        let losses = production
            .map(|production| {
                production
                    .conversion_losses
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let acceptance_id = AcceptanceId::new(format!("acceptance-{job_id}"))?;
        let mut report = AcceptanceReport {
            acceptance_id,
            job_id: job.job_id.clone(),
            plan_id: plan.plan_id.clone(),
            plan_hash: plan.canonical_plan_hash.clone(),
            project_id,
            revision_id,
            goal,
            required_outputs,
            technical_status,
            policy_status,
            review_status: ReviewStatus::Pending,
            delivery_status: DeliveryStatus::Blocked,
            losses,
            warnings: warnings.into_iter().collect(),
            evidence_refs: evidence_refs.into_iter().collect(),
            review: None,
            created_at_ms: now_ms,
            updated_at_ms: now_ms,
        };
        report.recompute_delivery_status();
        report.validate()?;
        repositories.delivery().insert_acceptance_report(&report)?;
        Ok(report)
    })
}

pub fn record_acceptance_review(
    uow: &mut dyn UnitOfWork,
    job_id: &JobId,
    decision: ReviewDecision,
    actor: &str,
    note: Option<&str>,
    now_ms: i64,
) -> CoreResult<AcceptanceReport> {
    within_transaction(uow, |repositories| {
        let mut report = repositories
            .delivery()
            .get_acceptance_report(job_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("acceptance report for job {job_id} was not found"))
            })?;
        if matches!(decision, ReviewDecision::Accept)
            && !matches!(report.technical_status, TechnicalStatus::Passed)
        {
            return Err(CoreError::validation(
                "cannot accept a report whose technical status is not passed",
            ));
        }
        if matches!(decision, ReviewDecision::Accept)
            && matches!(report.policy_status, PolicyStatus::Missing)
        {
            return Err(CoreError::validation(
                "cannot accept a report with missing policy authorization evidence",
            ));
        }
        let review = ReviewRecord {
            review_id: ReviewId::new(format!("review-{job_id}"))?,
            acceptance_id: report.acceptance_id.clone(),
            decision,
            actor: actor.to_owned(),
            note: note.map(str::to_owned),
            reviewed_at_ms: now_ms,
        };
        review.validate()?;
        report.review_status = decision.status();
        report.review = Some(review);
        report.updated_at_ms = now_ms.max(report.created_at_ms);
        report.recompute_delivery_status();
        report.validate()?;
        repositories.delivery().update_acceptance_report(&report)?;
        Ok(report)
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExportAuthorization {
    pub job_id: JobId,
    pub acceptance_id: AcceptanceId,
    pub artifact: Artifact,
}

/// External export is only allowed for an artifact that is part of an
/// accepted AcceptanceReport. The report stays the delivery authority; an
/// exported file never becomes Content or Blob state.
pub fn authorize_artifact_export(
    uow: &mut dyn UnitOfWork,
    job_id: &JobId,
    artifact_id: &ArtifactId,
) -> CoreResult<ExportAuthorization> {
    within_transaction(uow, |repositories| {
        let report = repositories
            .delivery()
            .get_acceptance_report(job_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("acceptance report for job {job_id} was not found"))
            })?;
        if report.delivery_status != DeliveryStatus::Accepted {
            return Err(CoreError::authorization_required(
                "external export requires an accepted acceptance report",
            ));
        }
        let expected = report
            .required_outputs
            .iter()
            .flat_map(|output| output.artifacts.iter())
            .find(|artifact| artifact.artifact_id == *artifact_id)
            .ok_or_else(|| {
                CoreError::validation(format!(
                    "artifact {artifact_id} is not an accepted required output"
                ))
            })?;
        let artifact = repositories
            .content()
            .get_artifact(artifact_id)?
            .ok_or_else(|| CoreError::not_found(format!("artifact {artifact_id} was not found")))?;
        if artifact.content_hash != expected.content_hash {
            return Err(CoreError::new(
                autov_contracts::error::ErrorCode::BlobCorrupt,
                "accepted artifact hash no longer matches the stored artifact",
            ));
        }
        Ok(ExportAuthorization {
            job_id: job_id.clone(),
            acceptance_id: report.acceptance_id,
            artifact,
        })
    })
}

pub fn record_export_receipt(uow: &mut dyn UnitOfWork, receipt: &ExportReceipt) -> CoreResult<()> {
    within_transaction(uow, |repositories| {
        repositories.delivery().insert_export_receipt(receipt)
    })
}

pub fn list_export_receipts(
    uow: &mut dyn UnitOfWork,
    job_id: &JobId,
) -> CoreResult<Vec<ExportReceipt>> {
    within_transaction(uow, |repositories| {
        repositories.delivery().list_export_receipts(job_id)
    })
}
