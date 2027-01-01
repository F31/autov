use autov_contracts::agent_run::{
    AgentRunLimits, AgentRunMode, AgentRunPendingItem, AgentRunRecord, AgentRunStatus,
    AgentRunStopReason,
};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{JobId, ProjectId, ProposalId, RevisionId};

fn run(limits: AgentRunLimits, jobs: Vec<&str>) -> AgentRunRecord {
    AgentRunRecord::new(
        "run-1".to_owned(),
        ProjectId::new("run-project").unwrap(),
        RevisionId::new("run-revision").unwrap(),
        AgentRunMode::Assisted,
        limits,
        jobs.into_iter()
            .map(|job| JobId::new(job).unwrap())
            .collect(),
        1_000,
    )
    .expect("agent run")
}

fn limits() -> AgentRunLimits {
    AgentRunLimits {
        max_steps: 10,
        max_elapsed_ms: 10_000,
        max_cost_units: 1_000,
        max_consecutive_failures: 3,
    }
}

#[test]
fn agent_run_stops_at_limits_and_repeated_failures_reset_on_success() {
    let mut limited = run(
        AgentRunLimits {
            max_steps: 2,
            ..limits()
        },
        Vec::new(),
    );
    assert_eq!(limited.record_step(true, 1, 1, 1_001).unwrap(), None);
    assert_eq!(
        limited.record_step(true, 1, 1, 1_002).unwrap(),
        Some(AgentRunStopReason::MaxSteps)
    );
    assert_eq!(limited.status, AgentRunStatus::Stopped);
    assert_eq!(
        limited.record_step(true, 1, 1, 1_003).unwrap_err().code,
        ErrorCode::ValidationFailed
    );
    let mut failures = run(
        AgentRunLimits {
            max_consecutive_failures: 2,
            ..limits()
        },
        Vec::new(),
    );
    assert_eq!(failures.record_step(false, 1, 1, 1_001).unwrap(), None);
    assert_eq!(failures.record_step(true, 1, 1, 1_002).unwrap(), None);
    assert_eq!(failures.record_step(false, 1, 1, 1_003).unwrap(), None);
    assert_eq!(
        failures.record_step(false, 1, 1, 1_004).unwrap(),
        Some(AgentRunStopReason::ConsecutiveFailures)
    );
    let mut timed = run(
        AgentRunLimits {
            max_elapsed_ms: 5,
            ..limits()
        },
        Vec::new(),
    );
    assert_eq!(
        timed.record_step(true, 5, 1, 1_001).unwrap(),
        Some(AgentRunStopReason::MaxElapsedMs)
    );
    let mut cost = run(
        AgentRunLimits {
            max_cost_units: 5,
            ..limits()
        },
        Vec::new(),
    );
    assert_eq!(
        cost.record_step(true, 1, 5, 1_001).unwrap(),
        Some(AgentRunStopReason::MaxCostUnits)
    );
}

#[test]
fn agent_run_interruption_preserves_authorized_jobs_and_requires_reload() {
    let mut record = run(limits(), vec!["job-authorized-1", "job-authorized-2"]);
    let recovery = record.interrupt(1_001).expect("interrupt");
    assert_eq!(record.status, AgentRunStatus::Interrupted);
    assert!(recovery.must_reload_current_revision);
    assert!(recovery.must_reload_authorization);
    assert!(recovery.must_reload_job_state);
    assert_eq!(recovery.preserved_job_ids.len(), 2);
    assert!(recovery.cancel_job_ids.is_empty());
    assert_eq!(record.status, AgentRunStatus::Interrupted);
    record.resume_after_reload(1_002).expect("resume");
    assert_eq!(record.status, AgentRunStatus::Running);
    record.cancel(1_003).expect("cancel");
    assert_eq!(record.status, AgentRunStatus::Stopped);
    assert_eq!(record.stop_reason, Some(AgentRunStopReason::Cancelled));
}

#[test]
fn agent_run_safe_stop_records_bounded_pending_items() {
    let mut record = run(limits(), vec!["job-authorized-1"]);
    record
        .stop_for_pending(
            AgentRunStopReason::PermissionDenied,
            vec![AgentRunPendingItem::AuthorizationRequired {
                tool_name: "create_import_plan".to_owned(),
            }],
            1_001,
        )
        .expect("stop with pending authorization");
    assert_eq!(record.status, AgentRunStatus::Stopped);
    assert_eq!(
        record.stop_reason,
        Some(AgentRunStopReason::PermissionDenied)
    );
    assert_eq!(record.pending_items.len(), 1);
    record
        .attach_pending_items(
            vec![
                AgentRunPendingItem::ProposalAdoption {
                    proposal_id: ProposalId::new("proposal-pending").unwrap(),
                },
                AgentRunPendingItem::AuthorizationRequired {
                    tool_name: "create_import_plan".to_owned(),
                },
            ],
            1_002,
        )
        .expect("attach pending proposal");
    assert_eq!(
        record.pending_items.len(),
        2,
        "duplicate pending items are not repeated"
    );
    assert_eq!(
        record.authorized_job_ids.len(),
        1,
        "stopping does not cancel authorized jobs"
    );
    record.validate().expect("pending stop record validates");

    let mut running = run(limits(), Vec::new());
    assert_eq!(
        running
            .attach_pending_items(Vec::new(), 1_001)
            .unwrap_err()
            .code,
        ErrorCode::ValidationFailed
    );

    let mut legacy = serde_json::to_value(run(limits(), Vec::new())).unwrap();
    legacy.as_object_mut().unwrap().remove("pending_items");
    let decoded: AgentRunRecord = serde_json::from_value(legacy).unwrap();
    assert!(
        decoded.pending_items.is_empty(),
        "older persisted runs decode without pending items"
    );
}

#[test]
fn agent_run_completes_only_from_running_and_preserves_usage() {
    let mut record = run(limits(), vec!["job-authorized-1"]);
    record.record_step(true, 25, 7, 1_001).expect("step");
    record.complete(1_002).expect("complete");
    assert_eq!(record.status, AgentRunStatus::Completed);
    assert_eq!(record.stop_reason, None);
    assert_eq!(record.usage.steps, 1);
    assert_eq!(record.usage.elapsed_ms, 25);
    assert_eq!(record.usage.cost_units, 7);
    assert_eq!(record.authorized_job_ids.len(), 1);
    assert_eq!(
        record.complete(1_003).expect_err("already completed").code,
        ErrorCode::ValidationFailed
    );
    let mut interrupted = run(limits(), Vec::new());
    interrupted.interrupt(1_001).expect("interrupt");
    assert_eq!(
        interrupted
            .complete(1_002)
            .expect_err("interrupted cannot complete")
            .code,
        ErrorCode::ValidationFailed
    );
}
