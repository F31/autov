use crate::transaction::within_transaction;
use autov_contracts::error::{CoreError, CoreResult};
use autov_contracts::job::{Job, JobState};
use autov_contracts::observation::{
    CompactObservation, JobObservationRequest, ObservationIssue, ObservationSubjectKind,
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
        compact_job_observation(&request.scope, &job)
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
