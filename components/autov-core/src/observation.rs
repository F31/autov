use crate::transaction::within_transaction;
use autov_contracts::content::ImportReport;
use autov_contracts::delivery::{AcceptanceReport, PolicyStatus, ReviewStatus, TechnicalStatus};
use autov_contracts::error::{CoreError, CoreResult};
use autov_contracts::job::{Job, JobState};
use autov_contracts::observation::{
    AcceptanceObservationRequest, CompactObservation, ImportObservationRequest,
    JobObservationRequest, ObservationIssue, ObservationSubjectKind,
};
use autov_contracts::ports::UnitOfWork;

pub fn job_compact_observation(
    uow: &mut dyn UnitOfWork,
    request: &JobObservationRequest,
) -> CoreResult<CompactObservation> {
    request.scope.validate()?;
    within_transaction(uow, |repositories| {
        let job = repositories
            .jobs()
            .get_job(&request.job_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("observation job {} was not found", request.job_id))
            })?;
        let mut observation = compact_job_observation(&request.scope, &job)?;
        apply_evidence_limit(&mut observation, request.max_evidence_refs)?;
        Ok(observation)
    })
}

fn compact_job_observation(
    scope: &autov_contracts::observation::ObservationScope,
    job: &Job,
) -> CoreResult<CompactObservation> {
    let domain_status = serde_json::to_value(job.state)
        .map_err(|error| CoreError::validation(format!("job state encoding failed: {error}")))?
        .as_str()
        .unwrap_or("unknown")
        .to_owned();
    let mut blocking_issues = Vec::new();
    if job.state == JobState::Failed {
        let message = job
            .terminal_reason
            .as_deref()
            .unwrap_or("job failed")
            .chars()
            .take(2048)
            .collect::<String>();
        blocking_issues.push(ObservationIssue {
            code: "job_failed".to_owned(),
            message,
        });
    }
    let unchecked_gaps = if job.state.is_terminal() {
        Vec::new()
    } else {
        vec!["job_not_terminal".to_owned()]
    };
    let observation = CompactObservation {
        scope: scope.clone(),
        subject_kind: ObservationSubjectKind::Job,
        subject_id: job.job_id.as_str().to_owned(),
        domain_status,
        summary: format!(
            "job {} {:?} {}/{} nodes",
            job.job_id, job.state, job.progress.completed_nodes, job.progress.total_nodes
        ),
        object_refs: vec![
            job.job_id.as_str().to_owned(),
            job.plan_id.as_str().to_owned(),
        ],
        blocking_issues,
        authorization_gaps: Vec::new(),
        unchecked_gaps,
        review_state: None,
        evidence_refs: vec![job.plan_hash.as_str().to_owned()],
        full_report_ref: Some(format!("autov://jobs/{}", job.job_id.as_str())),
        truncated: false,
        omitted_count: 0,
    };
    observation.validate()?;
    Ok(observation)
}

pub fn acceptance_compact_observation(
    uow: &mut dyn UnitOfWork,
    request: &AcceptanceObservationRequest,
) -> CoreResult<CompactObservation> {
    request.scope.validate()?;
    within_transaction(uow, |repositories| {
        let report = repositories
            .delivery()
            .get_acceptance_report(&request.job_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "acceptance report for job {} was not found",
                    request.job_id
                ))
            })?;
        let mut observation = compact_acceptance_observation(&request.scope, &report)?;
        apply_evidence_limit(&mut observation, request.max_evidence_refs)?;
        Ok(observation)
    })
}

fn status_json(status: &impl serde::Serialize) -> CoreResult<String> {
    let value = serde_json::to_value(status).map_err(|error| {
        CoreError::validation(format!("acceptance status encoding failed: {error}"))
    })?;
    Ok(value.as_str().unwrap_or("unknown").to_owned())
}

/// Truncates only the evidence reference list. Blocking issues, authorization
/// gaps, unchecked gaps, review state and the full-report reference are never
/// removed by this limit.
fn apply_evidence_limit(
    observation: &mut CompactObservation,
    max_evidence_refs: Option<u32>,
) -> CoreResult<()> {
    let Some(max) = max_evidence_refs else {
        return Ok(());
    };
    let max = max as usize;
    if observation.evidence_refs.len() > max {
        let omitted = (observation.evidence_refs.len() - max) as u64;
        observation.evidence_refs.truncate(max);
        observation.omitted_count = observation.omitted_count.saturating_add(omitted);
        observation.truncated = true;
        observation.validate()?;
    }
    Ok(())
}

fn compact_acceptance_observation(
    scope: &autov_contracts::observation::ObservationScope,
    report: &AcceptanceReport,
) -> CoreResult<CompactObservation> {
    let technical = status_json(&report.technical_status)?;
    let policy = status_json(&report.policy_status)?;
    let review = status_json(&report.review_status)?;
    let delivery = status_json(&report.delivery_status)?;
    let mut blocking_issues = Vec::new();
    if report.technical_status == TechnicalStatus::Failed {
        blocking_issues.push(ObservationIssue {
            code: "technical_failed".to_owned(),
            message: "acceptance technical status is failed".to_owned(),
        });
    }
    if report.policy_status == PolicyStatus::Missing {
        blocking_issues.push(ObservationIssue {
            code: "policy_missing".to_owned(),
            message: "acceptance policy evidence is missing".to_owned(),
        });
    }
    if report.review_status == ReviewStatus::Rejected {
        blocking_issues.push(ObservationIssue {
            code: "review_rejected".to_owned(),
            message: "acceptance review was rejected".to_owned(),
        });
    }
    let mut authorization_gaps = Vec::new();
    if report.policy_status == PolicyStatus::Missing {
        authorization_gaps.push("policy_missing".to_owned());
    }
    let mut unchecked_gaps = Vec::new();
    if report.technical_status == TechnicalStatus::Pending {
        unchecked_gaps.push("technical_not_checked".to_owned());
    }
    for output in &report.required_outputs {
        if !output.satisfied {
            unchecked_gaps.push(format!("required_output_unsatisfied:{}", output.media_type));
        }
    }
    if report.evidence_refs.is_empty() {
        unchecked_gaps.push("evidence_missing".to_owned());
    }
    let mut object_refs = vec![
        report.acceptance_id.as_str().to_owned(),
        report.job_id.as_str().to_owned(),
        report.plan_id.as_str().to_owned(),
    ];
    if let Some(revision_id) = &report.revision_id {
        object_refs.push(revision_id.as_str().to_owned());
    }
    if let Some(project_id) = &report.project_id {
        object_refs.push(project_id.as_str().to_owned());
    }
    let observation = CompactObservation {
        scope: scope.clone(),
        subject_kind: ObservationSubjectKind::AcceptanceReport,
        subject_id: report.acceptance_id.as_str().to_owned(),
        domain_status: delivery.clone(),
        summary: format!(
            "acceptance {} technical={} policy={} review={} delivery={} losses={} warnings={}",
            report.acceptance_id,
            technical,
            policy,
            review,
            delivery,
            report.losses.len(),
            report.warnings.len()
        ),
        object_refs,
        blocking_issues,
        authorization_gaps,
        unchecked_gaps,
        review_state: Some(review),
        evidence_refs: report
            .evidence_refs
            .iter()
            .map(|hash| hash.as_str().to_owned())
            .collect(),
        full_report_ref: Some(format!(
            "autov://acceptance-reports/{}",
            report.acceptance_id.as_str()
        )),
        truncated: false,
        omitted_count: 0,
    };
    observation.validate()?;
    Ok(observation)
}

pub fn import_compact_observation(
    uow: &mut dyn UnitOfWork,
    request: &ImportObservationRequest,
) -> CoreResult<CompactObservation> {
    request.scope.validate()?;
    within_transaction(uow, |repositories| {
        let report = repositories
            .content()
            .get_import_report(&request.job_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "import report for job {} was not found",
                    request.job_id
                ))
            })?;
        let mut observation = compact_import_observation(&request.scope, &report)?;
        apply_evidence_limit(&mut observation, request.max_evidence_refs)?;
        Ok(observation)
    })
}

fn compact_import_observation(
    scope: &autov_contracts::observation::ObservationScope,
    report: &ImportReport,
) -> CoreResult<CompactObservation> {
    let source_kind = status_json(&report.source_kind)?;
    let mut authorization_gaps = Vec::new();
    if !report.rights.status.is_granted() || !report.rights.use_right.is_granted() {
        authorization_gaps.push("import_rights_not_granted".to_owned());
    }
    let observation = CompactObservation {
        scope: scope.clone(),
        subject_kind: ObservationSubjectKind::ImportReport,
        subject_id: report.import_id.as_str().to_owned(),
        domain_status: "imported".to_owned(),
        summary: format!(
            "import {} job={} source={} media={} bytes={} warnings={}",
            report.import_id,
            report.job_id,
            source_kind,
            report.media_type,
            report.byte_len,
            report.warnings.len()
        ),
        object_refs: vec![
            report.import_id.as_str().to_owned(),
            report.job_id.as_str().to_owned(),
            report.plan_id.as_str().to_owned(),
            report.asset_id.as_str().to_owned(),
        ],
        blocking_issues: Vec::new(),
        authorization_gaps,
        unchecked_gaps: Vec::new(),
        review_state: None,
        evidence_refs: vec![report.content_hash.as_str().to_owned()],
        full_report_ref: Some(format!("autov://import-reports/{}", report.job_id.as_str())),
        truncated: false,
        omitted_count: 0,
    };
    observation.validate()?;
    Ok(observation)
}
