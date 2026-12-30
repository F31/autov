use crate::transaction::within_transaction;
use autov_contracts::checks::{
    CheckCoverage, CheckIssue, CheckSeverity, CheckSnapshot, ListChecksRequest,
};
use autov_contracts::content::ImportReport;
use autov_contracts::delivery::{AcceptanceReport, PolicyStatus, ReviewStatus, TechnicalStatus};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::job::{ExecutionRecord, Job, JobState};
use autov_contracts::observation::{
    AcceptanceObservationRequest, ArtifactObservationRequest, CompactObservation,
    ExecutionObservationRequest, ImportObservationRequest, IssueObservationRequest,
    JobObservationRequest, ObservationDetail, ObservationDetailBody, ObservationDetailRequest,
    ObservationIssue, ObservationSubjectKind, PreviewObservationRequest,
};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::proposal::{ProposalDisposition, ProposalRecord};

fn ensure_scope_matches_subject(
    scope: &autov_contracts::observation::ObservationScope,
    workspace_id: &autov_contracts::ids::WorkspaceId,
    project_id: Option<&autov_contracts::ids::ProjectId>,
) -> CoreResult<()> {
    if &scope.workspace_id != workspace_id {
        return Err(CoreError::new(
            ErrorCode::WorkspaceMismatch,
            "observation scope targets a different workspace",
        ));
    }
    if let Some(expected_project) = &scope.project_id {
        if project_id != Some(expected_project) {
            return Err(CoreError::new(
                ErrorCode::AuthorizationRequired,
                "observation scope does not grant access to this subject project",
            ));
        }
    }
    Ok(())
}

fn ensure_plan_scope_matches(
    scope: &autov_contracts::observation::ObservationScope,
    plan: &autov_contracts::plan::PlanEnvelope,
) -> CoreResult<()> {
    ensure_scope_matches_subject(
        scope,
        plan.contract.scope.workspace_id(),
        plan.contract.scope.project_id(),
    )
}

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
        let plan = repositories
            .plans()
            .get_plan(&job.plan_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "plan {} for observation job {} was not found",
                    job.plan_id, job.job_id
                ))
            })?;
        ensure_plan_scope_matches(&request.scope, &plan)?;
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
        let plan = repositories
            .plans()
            .get_plan(&report.plan_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "plan {} for acceptance observation was not found",
                    report.plan_id
                ))
            })?;
        ensure_plan_scope_matches(&request.scope, &plan)?;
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
        let plan = repositories
            .plans()
            .get_plan(&report.plan_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "plan {} for import observation was not found",
                    report.plan_id
                ))
            })?;
        ensure_plan_scope_matches(&request.scope, &plan)?;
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

pub fn execution_compact_observation(
    uow: &mut dyn UnitOfWork,
    request: &ExecutionObservationRequest,
) -> CoreResult<CompactObservation> {
    request.scope.validate()?;
    within_transaction(uow, |repositories| {
        let records = repositories
            .execution_records()
            .list_execution_records(&request.job_id)?;
        if records.is_empty() {
            return Err(CoreError::not_found(format!(
                "execution records for job {} were not found",
                request.job_id
            )));
        }
        let job = repositories
            .jobs()
            .get_job(&request.job_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "job {} for execution observation was not found",
                    request.job_id
                ))
            })?;
        let plan = repositories
            .plans()
            .get_plan(&job.plan_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "plan {} for execution observation was not found",
                    job.plan_id
                ))
            })?;
        ensure_plan_scope_matches(&request.scope, &plan)?;
        let mut observation =
            compact_execution_observation(&request.scope, &request.job_id, &records)?;
        apply_evidence_limit(&mut observation, request.max_evidence_refs)?;
        Ok(observation)
    })
}

fn compact_execution_observation(
    scope: &autov_contracts::observation::ObservationScope,
    job_id: &autov_contracts::ids::JobId,
    records: &[ExecutionRecord],
) -> CoreResult<CompactObservation> {
    let mut providers = std::collections::BTreeSet::new();
    let mut node_ids = std::collections::BTreeSet::new();
    let mut evidence = std::collections::BTreeSet::new();
    let mut cache_hits = 0_u64;
    let mut cost_unknown = 0_u64;
    let mut cache_undeclared = 0_u64;
    for record in records {
        providers.insert(record.actual_provider.clone());
        node_ids.insert(record.node_id.as_str().to_owned());
        if record.actual_cache_hit {
            cache_hits += 1;
        }
        if record.cost_unknown {
            cost_unknown += 1;
        }
        if record.cache_undeclared {
            cache_undeclared += 1;
        }
        for hash in record
            .input_output_hashes
            .iter()
            .chain(record.diagnostic_refs.iter())
        {
            evidence.insert(hash.as_str().to_owned());
        }
    }
    let mut unchecked_gaps = Vec::new();
    if cost_unknown > 0 {
        unchecked_gaps.push("execution_cost_unknown".to_owned());
    }
    if cache_undeclared > 0 {
        unchecked_gaps.push("execution_cache_undeclared".to_owned());
    }
    let mut object_refs = vec![job_id.as_str().to_owned()];
    object_refs.extend(node_ids);
    let observation = CompactObservation {
        scope: scope.clone(),
        subject_kind: ObservationSubjectKind::ExecutionRecord,
        subject_id: job_id.as_str().to_owned(),
        domain_status: "executed".to_owned(),
        summary: format!(
            "execution records={} providers={} cache_hits={} cost_unknown={}",
            records.len(),
            providers.len(),
            cache_hits,
            cost_unknown
        ),
        object_refs,
        blocking_issues: Vec::new(),
        authorization_gaps: Vec::new(),
        unchecked_gaps,
        review_state: None,
        evidence_refs: evidence.into_iter().collect(),
        full_report_ref: Some(format!(
            "autov://jobs/{}/execution-records",
            job_id.as_str()
        )),
        truncated: false,
        omitted_count: 0,
    };
    observation.validate()?;
    Ok(observation)
}

pub fn preview_compact_observation(
    uow: &mut dyn UnitOfWork,
    request: &PreviewObservationRequest,
) -> CoreResult<CompactObservation> {
    request.scope.validate()?;
    let project_id = request
        .scope
        .project_id
        .as_ref()
        .ok_or_else(|| CoreError::validation("preview observation requires a project scope"))?;
    within_transaction(uow, |repositories| {
        let proposal = repositories
            .projects()
            .get_proposal(
                &request.scope.workspace_id,
                project_id,
                &request.scope.actor,
                &request.proposal_id,
            )?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "preview proposal {} was not found",
                    request.proposal_id
                ))
            })?;
        ensure_scope_matches_subject(
            &request.scope,
            &proposal.workspace_id,
            Some(&proposal.project_id),
        )?;
        let mut observation = compact_preview_observation(&request.scope, &proposal)?;
        apply_evidence_limit(&mut observation, request.max_evidence_refs)?;
        Ok(observation)
    })
}

fn compact_preview_observation(
    scope: &autov_contracts::observation::ObservationScope,
    proposal: &ProposalRecord,
) -> CoreResult<CompactObservation> {
    let mut object_refs = vec![
        proposal.proposal_id.as_str().to_owned(),
        proposal.base_revision_id.as_str().to_owned(),
    ];
    if let Some(revision_id) = &proposal.adopted_revision_id {
        object_refs.push(revision_id.as_str().to_owned());
    }
    for object in &proposal.changed_objects {
        object_refs.push(format!("{}:{}", object.kind, object.id));
    }
    for scene_id in &proposal.affected_scene_ids {
        object_refs.push(scene_id.as_str().to_owned());
    }
    let mut blocking_issues = Vec::new();
    for requirement in &proposal.missing_requirements {
        blocking_issues.push(ObservationIssue {
            code: "missing_requirement".to_owned(),
            message: requirement.chars().take(2048).collect(),
        });
    }
    let mut unchecked_gaps = Vec::new();
    if proposal.disposition == ProposalDisposition::Pending {
        unchecked_gaps.push("preview_not_adopted".to_owned());
    }
    let mut evidence_refs = std::collections::BTreeSet::new();
    evidence_refs.insert(proposal.command_digest.as_str().to_owned());
    for draft in &proposal.input_drafts {
        evidence_refs.insert(draft.content_digest.as_str().to_owned());
    }
    let observation = CompactObservation {
        scope: scope.clone(),
        subject_kind: ObservationSubjectKind::ChangeImpactPreview,
        subject_id: proposal.proposal_id.as_str().to_owned(),
        domain_status: proposal.disposition.as_str().to_owned(),
        summary: format!(
            "preview proposal {} disposition={} changed_objects={} affected_scenes={} warnings={} missing_requirements={}",
            proposal.proposal_id,
            proposal.disposition.as_str(),
            proposal.changed_objects.len(),
            proposal.affected_scene_ids.len(),
            proposal.warnings.len(),
            proposal.missing_requirements.len()
        ),
        object_refs,
        blocking_issues,
        authorization_gaps: Vec::new(),
        unchecked_gaps,
        review_state: Some(proposal.disposition.as_str().to_owned()),
        evidence_refs: evidence_refs.into_iter().collect(),
        full_report_ref: Some(format!("autov://proposals/{}", proposal.proposal_id.as_str())),
        truncated: false,
        omitted_count: 0,
    };
    observation.validate()?;
    Ok(observation)
}

pub fn issue_compact_observation(
    uow: &mut dyn UnitOfWork,
    request: &IssueObservationRequest,
    now_ms: i64,
) -> CoreResult<CompactObservation> {
    request.scope.validate()?;
    let project_id = request
        .scope
        .project_id
        .as_ref()
        .ok_or_else(|| CoreError::validation("issue observation requires a project scope"))?;
    let project = within_transaction(uow, |repositories| {
        repositories.projects().get_project(project_id)
    })?;
    let project = project.ok_or_else(|| {
        CoreError::not_found(format!(
            "project {} for issue observation was not found",
            project_id
        ))
    })?;
    ensure_scope_matches_subject(&request.scope, &project.workspace_id, Some(project_id))?;
    let snapshot = crate::checks::list_checks(
        uow,
        &ListChecksRequest {
            workspace_id: request.scope.workspace_id.clone(),
            project_id: project_id.clone(),
            actor_id: request.scope.actor.clone(),
            revision_id: request.revision_id.clone(),
            scopes: request.scopes.clone(),
        },
        now_ms,
    )?;
    let mut observation = issue_observation_from_snapshot(&request.scope, &snapshot)?;
    apply_evidence_limit(&mut observation, request.max_evidence_refs)?;
    Ok(observation)
}

pub fn issue_observation_from_snapshot(
    scope: &autov_contracts::observation::ObservationScope,
    snapshot: &CheckSnapshot,
) -> CoreResult<CompactObservation> {
    let mut object_refs = vec![
        snapshot.snapshot_id.clone(),
        snapshot.project_id.as_str().to_owned(),
        snapshot.revision_id.as_str().to_owned(),
        snapshot.head_revision_id.as_str().to_owned(),
    ];
    let mut blocking_issues = Vec::new();
    let mut evidence = std::collections::BTreeSet::new();
    evidence.insert(snapshot.input_digest.as_str().to_owned());
    for issue in snapshot.issues.iter().chain(snapshot.draft_issues.iter()) {
        for hash in &issue.evidence_refs {
            evidence.insert(hash.as_str().to_owned());
        }
    }
    for issue in &snapshot.issues {
        if issue.severity != CheckSeverity::Error {
            continue;
        }
        object_refs.push(issue.issue_id.clone());
        blocking_issues.push(issue_to_observation(issue));
    }
    let mut unchecked_gaps = Vec::new();
    if !snapshot.complete {
        unchecked_gaps.push("checks_incomplete".to_owned());
    }
    if snapshot.stale {
        unchecked_gaps.push("check_snapshot_stale".to_owned());
    }
    for status in &snapshot.scopes {
        if status.coverage != CheckCoverage::Executed {
            unchecked_gaps.push(format!(
                "check_scope_{}:{}",
                status_json(&status.coverage)?,
                status_json(&status.scope)?
            ));
        }
    }
    let domain_status = if snapshot.stale {
        "stale"
    } else if !snapshot.complete {
        "incomplete"
    } else if snapshot.passed {
        "passed"
    } else {
        "blocked"
    };
    let observation = CompactObservation {
        scope: scope.clone(),
        subject_kind: ObservationSubjectKind::IssueRecord,
        subject_id: snapshot.input_digest.as_str().to_owned(),
        domain_status: domain_status.to_owned(),
        summary: format!(
            "checks issues={} blocking={} errors={} warnings={} info={} drafts={} stale={} complete={}",
            snapshot.issues.len(),
            snapshot.counts.blocking,
            snapshot.counts.error,
            snapshot.counts.warning,
            snapshot.counts.info,
            snapshot.draft_issues.len(),
            snapshot.stale,
            snapshot.complete
        ),
        object_refs,
        blocking_issues,
        authorization_gaps: Vec::new(),
        unchecked_gaps,
        review_state: None,
        evidence_refs: evidence.into_iter().collect(),
        full_report_ref: Some(format!(
            "autov://check-snapshots/{}",
            snapshot.snapshot_id
        )),
        truncated: false,
        omitted_count: 0,
    };
    observation.validate()?;
    Ok(observation)
}

fn issue_to_observation(issue: &CheckIssue) -> ObservationIssue {
    let mut message = issue.message.clone();
    if let Some(suggestion) = &issue.suggestion {
        message.push_str(" | suggestion: ");
        message.push_str(suggestion);
    }
    ObservationIssue {
        code: issue.rule_id.clone(),
        message: message.chars().take(2048).collect(),
    }
}

pub fn artifact_compact_observation(
    uow: &mut dyn UnitOfWork,
    request: &ArtifactObservationRequest,
) -> CoreResult<CompactObservation> {
    request.scope.validate()?;
    let job = crate::job::load_job(uow, &request.job_id)?;
    let plan = within_transaction(uow, |repositories| {
        repositories.plans().get_plan(&job.plan_id)
    })?;
    let plan = plan.ok_or_else(|| {
        CoreError::not_found(format!(
            "plan {} for artifact observation was not found",
            job.plan_id
        ))
    })?;
    ensure_plan_scope_matches(&request.scope, &plan)?;
    let references = crate::job::job_result_refs(uow, &request.job_id)?;
    let entries = within_transaction(uow, |repositories| {
        let mut entries = Vec::new();
        for reference in &references {
            let artifact = repositories
                .content()
                .get_artifact(&reference.artifact_id)?;
            entries.push((reference.clone(), artifact));
        }
        Ok(entries)
    })?;
    let mut observation = compact_artifact_observation(&request.scope, &job, &entries)?;
    apply_evidence_limit(&mut observation, request.max_evidence_refs)?;
    Ok(observation)
}

fn compact_artifact_observation(
    scope: &autov_contracts::observation::ObservationScope,
    job: &Job,
    entries: &[(
        autov_contracts::content::ArtifactRef,
        Option<autov_contracts::content::Artifact>,
    )],
) -> CoreResult<CompactObservation> {
    let mut object_refs = vec![
        job.job_id.as_str().to_owned(),
        job.plan_id.as_str().to_owned(),
    ];
    let mut evidence = std::collections::BTreeSet::new();
    let mut media_types = std::collections::BTreeSet::new();
    let mut blocked = Vec::new();
    let mut unchecked_gaps = Vec::new();
    let mut resolved_count = 0_u64;
    let mut missing_count = 0_u64;
    let mut total_bytes = 0_u64;
    for (reference, artifact) in entries {
        object_refs.push(reference.artifact_id.as_str().to_owned());
        evidence.insert(reference.content_hash.as_str().to_owned());
        match artifact {
            Some(artifact) => {
                if artifact.content_hash != reference.content_hash {
                    blocked.push(ObservationIssue {
                        code: "artifact_hash_mismatch".to_owned(),
                        message: format!(
                            "artifact {} content hash does not match its result reference",
                            artifact.artifact_id
                        ),
                    });
                }
                resolved_count += 1;
                total_bytes = total_bytes.saturating_add(artifact.byte_len);
                media_types.insert(artifact.media_type.clone());
            }
            None => {
                missing_count += 1;
                unchecked_gaps.push(format!(
                    "artifact_missing:{}",
                    reference.artifact_id.as_str()
                ));
            }
        }
    }
    if entries.is_empty() {
        unchecked_gaps.push("no_artifacts_recorded".to_owned());
    }
    let job_state = status_json(&job.state)?;
    let observation = CompactObservation {
        scope: scope.clone(),
        subject_kind: ObservationSubjectKind::ArtifactManifest,
        subject_id: job.job_id.as_str().to_owned(),
        domain_status: job_state.clone(),
        summary: format!(
            "artifact manifest references={} resolved={} missing={} total_bytes={} media_types={} job_state={}",
            entries.len(),
            resolved_count,
            missing_count,
            total_bytes,
            media_types.len(),
            job_state
        ),
        object_refs,
        blocking_issues: blocked,
        authorization_gaps: Vec::new(),
        unchecked_gaps,
        review_state: None,
        evidence_refs: evidence.into_iter().collect(),
        full_report_ref: Some(format!(
            "autov://jobs/{}/artifact-manifest",
            job.job_id.as_str()
        )),
        truncated: false,
        omitted_count: 0,
    };
    observation.validate()?;
    Ok(observation)
}

fn load_scoped_job_detail(
    uow: &mut dyn UnitOfWork,
    scope: &autov_contracts::observation::ObservationScope,
    job_id: &autov_contracts::ids::JobId,
) -> CoreResult<Job> {
    within_transaction(uow, |repositories| {
        let job = repositories.jobs().get_job(job_id)?.ok_or_else(|| {
            CoreError::not_found(format!("observation detail job {job_id} was not found"))
        })?;
        let plan = repositories
            .plans()
            .get_plan(&job.plan_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "plan {} for observation detail was not found",
                    job.plan_id
                ))
            })?;
        ensure_plan_scope_matches(scope, &plan)?;
        Ok(job)
    })
}

pub fn observation_detail(
    uow: &mut dyn UnitOfWork,
    request: &ObservationDetailRequest,
    now_ms: i64,
) -> CoreResult<ObservationDetail> {
    request.scope.validate()?;
    if request.subject_id.trim().is_empty() {
        return Err(CoreError::validation(
            "observation detail subject id must not be empty",
        ));
    }
    let detail = match request.subject_kind {
        ObservationSubjectKind::Job => {
            let job_id = autov_contracts::ids::JobId::new(&request.subject_id)?;
            let job = load_scoped_job_detail(uow, &request.scope, &job_id)?;
            ObservationDetailBody::Job { job }
        }
        ObservationSubjectKind::ExecutionRecord => {
            let job_id = autov_contracts::ids::JobId::new(&request.subject_id)?;
            load_scoped_job_detail(uow, &request.scope, &job_id)?;
            let records = within_transaction(uow, |repositories| {
                repositories
                    .execution_records()
                    .list_execution_records(&job_id)
            })?;
            if records.is_empty() {
                return Err(CoreError::not_found(format!(
                    "execution records for job {} were not found",
                    request.subject_id
                )));
            }
            ObservationDetailBody::ExecutionRecords { records }
        }
        ObservationSubjectKind::IssueRecord => {
            let project_id =
                request.scope.project_id.as_ref().ok_or_else(|| {
                    CoreError::validation("issue detail requires a project scope")
                })?;
            let snapshot = crate::checks::list_checks(
                uow,
                &ListChecksRequest {
                    workspace_id: request.scope.workspace_id.clone(),
                    project_id: project_id.clone(),
                    actor_id: request.scope.actor.clone(),
                    revision_id: request.revision_id.clone(),
                    scopes: request.scopes.clone(),
                },
                now_ms,
            )?;
            if snapshot.input_digest.as_str() != request.subject_id {
                return Err(CoreError::not_found(
                    "check snapshot detail subject does not match the rebuilt snapshot input digest",
                ));
            }
            ObservationDetailBody::CheckSnapshot { snapshot }
        }
        ObservationSubjectKind::ChangeImpactPreview => {
            let project_id =
                request.scope.project_id.as_ref().ok_or_else(|| {
                    CoreError::validation("preview detail requires a project scope")
                })?;
            let proposal_id = autov_contracts::ids::ProposalId::new(&request.subject_id)?;
            let proposal = within_transaction(uow, |repositories| {
                let proposal = repositories
                    .projects()
                    .get_proposal(
                        &request.scope.workspace_id,
                        project_id,
                        &request.scope.actor,
                        &proposal_id,
                    )?
                    .ok_or_else(|| {
                        CoreError::not_found(format!(
                            "preview detail proposal {} was not found",
                            request.subject_id
                        ))
                    })?;
                ensure_scope_matches_subject(
                    &request.scope,
                    &proposal.workspace_id,
                    Some(&proposal.project_id),
                )?;
                Ok(proposal)
            })?;
            ObservationDetailBody::ChangeImpactPreview { proposal }
        }
        ObservationSubjectKind::ArtifactManifest => {
            let job_id = autov_contracts::ids::JobId::new(&request.subject_id)?;
            let job = load_scoped_job_detail(uow, &request.scope, &job_id)?;
            let references = crate::job::job_result_refs(uow, &job_id)?;
            let artifacts = within_transaction(uow, |repositories| {
                let mut artifacts = Vec::new();
                for reference in &references {
                    if let Some(artifact) = repositories
                        .content()
                        .get_artifact(&reference.artifact_id)?
                    {
                        artifacts.push(artifact);
                    }
                }
                Ok(artifacts)
            })?;
            ObservationDetailBody::ArtifactManifest {
                job,
                references,
                artifacts,
            }
        }
        ObservationSubjectKind::ImportReport => {
            let import_id = autov_contracts::ids::ImportSessionId::new(&request.subject_id)?;
            let report = within_transaction(uow, |repositories| {
                let report = repositories
                    .content()
                    .get_import_report_by_import_id(&import_id)?
                    .ok_or_else(|| {
                        CoreError::not_found(format!(
                            "import detail report {} was not found",
                            request.subject_id
                        ))
                    })?;
                if report.import_id != import_id {
                    return Err(CoreError::not_found(
                        "import detail report does not belong to the requested import",
                    ));
                }
                let plan = repositories
                    .plans()
                    .get_plan(&report.plan_id)?
                    .ok_or_else(|| {
                        CoreError::not_found(format!(
                            "plan {} for import detail was not found",
                            report.plan_id
                        ))
                    })?;
                ensure_plan_scope_matches(&request.scope, &plan)?;
                Ok(report)
            })?;
            ObservationDetailBody::ImportReport { report }
        }
        ObservationSubjectKind::AcceptanceReport => {
            let acceptance_id = autov_contracts::ids::AcceptanceId::new(&request.subject_id)?;
            let report = within_transaction(uow, |repositories| {
                let report = repositories
                    .delivery()
                    .list_acceptance_reports()?
                    .into_iter()
                    .find(|report| report.acceptance_id == acceptance_id)
                    .ok_or_else(|| {
                        CoreError::not_found(format!(
                            "acceptance detail {} was not found",
                            request.subject_id
                        ))
                    })?;
                let plan = repositories
                    .plans()
                    .get_plan(&report.plan_id)?
                    .ok_or_else(|| {
                        CoreError::not_found(format!(
                            "plan {} for acceptance detail was not found",
                            report.plan_id
                        ))
                    })?;
                ensure_plan_scope_matches(&request.scope, &plan)?;
                Ok(report)
            })?;
            ObservationDetailBody::AcceptanceReport { report }
        }
    };
    Ok(ObservationDetail {
        scope: request.scope.clone(),
        subject_kind: request.subject_kind,
        subject_id: request.subject_id.clone(),
        detail,
    })
}
